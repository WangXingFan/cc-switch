//! Repository discovery cache, keyed by host and repository coordinates.
use super::*;
use futures::{stream, StreamExt};

#[derive(Clone, Serialize, Deserialize)]
struct CachedDiscovery {
    commit: String,
    branch: String,
    skills: Vec<DiscoverableSkill>,
}

#[derive(Debug)]
struct ProbedGitRef {
    branch: String,
    commit_sha: String,
    from_head_symref: bool,
}

enum GitRefParseOutcome {
    NeedMore,
    Invalid,
    Complete(Option<ProbedGitRef>),
}

static DISCOVERY_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

static CACHE_REVISION: AtomicU64 = AtomicU64::new(0);
pub(super) fn invalidate_cache() {
    CACHE_REVISION.fetch_add(1, Ordering::SeqCst);
    let _ = fs::remove_file(get_app_config_dir().join("skill-discovery-cache.json"));
}

impl SkillService {
    fn is_default_branch_sentinel(branch: &str) -> bool {
        branch.trim().is_empty() || branch.eq_ignore_ascii_case("HEAD")
    }

    async fn probe_discovery_ref(repo: &SkillRepo) -> Result<ProbedGitRef> {
        Self::validate_repo_ref(&repo.owner, &repo.name, &repo.branch)?;
        let url = format!(
            "https://github.com/{}/{}/info/refs?service=git-upload-pack",
            repo.owner, repo.name
        );
        let mut response = crate::proxy::http_client::get()
            .get(url)
            .timeout(std::time::Duration::from_secs(10))
            .send()
            .await?
            .error_for_status()?;
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await? {
            if bytes.len() + chunk.len() > 512 * 1024 {
                return Err(anyhow!("Git references exceed discovery limit"));
            }
            bytes.extend_from_slice(&chunk);
            match Self::parse_git_info_refs(&bytes, &repo.branch, false) {
                GitRefParseOutcome::Complete(Some(reference)) => return Ok(reference),
                GitRefParseOutcome::Invalid | GitRefParseOutcome::Complete(None) => {
                    return Err(anyhow!("Invalid Git references"))
                }
                GitRefParseOutcome::NeedMore => {}
            }
        }
        match Self::parse_git_info_refs(&bytes, &repo.branch, true) {
            GitRefParseOutcome::Complete(Some(reference)) => Ok(reference),
            _ => Err(anyhow!("Repository branch not found")),
        }
    }

    pub async fn discover_available_cached(
        &self,
        repos: Vec<SkillRepo>,
        force_refresh: bool,
        db: Option<&Database>,
    ) -> Result<Vec<DiscoverableSkill>> {
        // Serialize discovery only, so two page mounts cannot overwrite each other's cache.
        let _guard = DISCOVERY_LOCK.lock().await;
        let revision = CACHE_REVISION.load(Ordering::SeqCst);
        let cache_path = get_app_config_dir().join("skill-discovery-cache.json");
        let mut cache: HashMap<String, CachedDiscovery> = match fs::read(&cache_path) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|error| {
                log::warn!("Failed to parse Skills discovery cache: {error}");
                HashMap::new()
            }),
            Err(error) => {
                if error.kind() != std::io::ErrorKind::NotFound {
                    log::warn!("Failed to read Skills discovery cache: {error}");
                }
                HashMap::new()
            }
        };
        let jobs: Vec<_> = repos
            .into_iter()
            .filter(|repo| repo.enabled)
            .map(|repo| {
                let key = format!("{}/{}/{}/{}", repo.host, repo.owner, repo.name, repo.branch);
                let cached = cache.get(&key).cloned();
                (repo, key, cached)
            })
            .collect();
        let mut tasks = stream::iter(jobs.into_iter().map(|(repo, key, cached)| async move {
            if !force_refresh {
                if let Some(entry) = cached.clone() {
                    return (repo, key, Ok(entry), false);
                }
            }
            let result = async {
                Self::validate_repo(&repo)?;
                if repo.host != GITHUB_HOST || self.repo_token(&repo.host).await?.is_some() {
                    let (temp, branch) = timeout(
                        std::time::Duration::from_secs(60),
                        self.download_repo(&repo),
                    )
                    .await??;
                    let mut resolved = repo.clone();
                    resolved.branch = branch.clone();
                    let platform = self.known_platform(&repo.host);
                    let skills = tokio::task::spawn_blocking(move || {
                        let service = SkillService::new();
                        service.remember_platform(&resolved.host, platform, 0);
                        let mut skills = Vec::new();
                        service.scan_dir_recursive(
                            temp.path(),
                            temp.path(),
                            &resolved,
                            &mut skills,
                        )?;
                        Ok::<_, anyhow::Error>(skills)
                    })
                    .await??;
                    return Ok((
                        CachedDiscovery {
                            commit: String::new(),
                            branch,
                            skills,
                        },
                        false,
                    ));
                }
                let reference = Self::probe_discovery_ref(&repo).await?;
                if let Some(entry) = cached {
                    if entry.commit == reference.commit_sha {
                        return Ok((entry, reference.from_head_symref));
                    }
                }
                let temp = tempfile::tempdir()?;
                let url = format!(
                    "https://github.com/{}/{}/archive/{}.zip",
                    repo.owner, repo.name, reference.commit_sha
                );
                timeout(
                    std::time::Duration::from_secs(60),
                    self.download_and_extract(&url, temp.path(), None),
                )
                .await??;
                let mut resolved_repo = repo.clone();
                resolved_repo.branch = reference.branch.clone();
                let skills = tokio::task::spawn_blocking(move || {
                    let mut skills = Vec::new();
                    SkillService::new().scan_dir_recursive(
                        temp.path(),
                        temp.path(),
                        &resolved_repo,
                        &mut skills,
                    )?;
                    Ok::<_, anyhow::Error>(skills)
                })
                .await??;
                Ok::<_, anyhow::Error>((
                    CachedDiscovery {
                        commit: reference.commit_sha,
                        branch: reference.branch,
                        skills,
                    },
                    reference.from_head_symref,
                ))
            }
            .await;
            match result {
                Ok((entry, resolved_head)) => (repo, key, Ok(entry), resolved_head),
                Err(error) => (repo, key, Err(error), false),
            }
        }))
        .buffer_unordered(3);
        let mut skills = Vec::new();
        while let Some((mut repo, key, result, resolved_head)) = tasks.next().await {
            if CACHE_REVISION.load(Ordering::SeqCst) != revision {
                return Err(anyhow!(
                    "Skill repository credentials changed during refresh"
                ));
            }
            match result {
                Ok(entry) => {
                    skills.extend(entry.skills.clone());
                    if resolved_head && Self::is_default_branch_sentinel(&repo.branch) {
                        if let Some(db) = db {
                            db.update_skill_repo_branch(
                                &repo.host,
                                &repo.owner,
                                &repo.name,
                                &repo.branch,
                                &entry.branch,
                            )?;
                        }
                        repo.branch = entry.branch.clone();
                        cache.insert(
                            format!("{}/{}/{}/{}", repo.host, repo.owner, repo.name, repo.branch),
                            entry.clone(),
                        );
                    }
                    cache.insert(key, entry);
                }
                Err(error) => {
                    log::warn!("Skills discovery {}/{}: {error}", repo.owner, repo.name);
                    if let Some(entry) = cache.get(&key) {
                        skills.extend(entry.skills.clone());
                    }
                }
            }
        }
        if let Err(error) = crate::config::write_json_file(&cache_path, &cache) {
            log::warn!("Failed to save Skills discovery cache: {error}");
        }
        Self::deduplicate_discoverable_skills(&mut skills);
        skills.sort_by_key(|skill| skill.name.to_lowercase());
        Ok(skills)
    }

    fn parse_git_info_refs(data: &[u8], configured_branch: &str, eof: bool) -> GitRefParseOutcome {
        let mut pos = 0usize;
        let mut main_oid: Option<String> = None;
        let mut master_oid: Option<String> = None;
        let mut seen_past_heads = false;
        let mut truncated = false;
        let want_default = Self::is_default_branch_sentinel(configured_branch);

        while pos < data.len() {
            if pos + 4 > data.len() {
                truncated = eof;
                break;
            }
            let Ok(len_str) = std::str::from_utf8(&data[pos..pos + 4]) else {
                return GitRefParseOutcome::Invalid;
            };
            let Ok(len) = usize::from_str_radix(len_str, 16) else {
                return GitRefParseOutcome::Invalid;
            };
            if len == 0 || len == 1 || len == 2 {
                pos += 4;
                continue;
            }
            if len < 4 {
                return GitRefParseOutcome::Invalid;
            }
            if pos + len > data.len() {
                truncated = eof;
                break;
            }
            let payload = &data[pos + 4..pos + len];
            pos += len;

            let payload = payload.strip_suffix(b"\n").unwrap_or(payload);
            if payload.is_empty() || payload.starts_with(b"#") {
                continue;
            }
            let (ref_bytes, caps_bytes) = match payload.iter().position(|&b| b == 0) {
                Some(nul) => (&payload[..nul], Some(&payload[nul + 1..])),
                None => (payload, None),
            };
            let Ok(ref_line) = std::str::from_utf8(ref_bytes) else {
                continue;
            };
            let Some((oid, refname)) = ref_line.split_once(' ') else {
                continue;
            };
            let valid_oid = (oid.len() == 40 || oid.len() == 64)
                && oid.bytes().all(|b| b.is_ascii_hexdigit())
                && !oid.bytes().all(|b| b == b'0');
            if !valid_oid {
                continue;
            }

            if refname == "HEAD" && want_default {
                if let Some(caps) = caps_bytes.and_then(|b| std::str::from_utf8(b).ok()) {
                    for cap in caps.split_ascii_whitespace() {
                        if let Some(branch) = cap.strip_prefix("symref=HEAD:refs/heads/") {
                            if Self::is_valid_git_branch(branch)
                                && !Self::is_default_branch_sentinel(branch)
                            {
                                return GitRefParseOutcome::Complete(Some(ProbedGitRef {
                                    branch: branch.to_string(),
                                    commit_sha: oid.to_string(),
                                    from_head_symref: true,
                                }));
                            }
                        }
                    }
                }
            } else if let Some(branch) = refname.strip_prefix("refs/heads/") {
                if !want_default && branch == configured_branch {
                    return GitRefParseOutcome::Complete(Some(ProbedGitRef {
                        branch: branch.to_string(),
                        commit_sha: oid.to_string(),
                        from_head_symref: false,
                    }));
                }
                if branch == "main" {
                    main_oid = Some(oid.to_string());
                } else if branch == "master" {
                    master_oid = Some(oid.to_string());
                }
            } else if refname > "refs/heads/" {
                seen_past_heads = true;
                break;
            }
        }

        if !eof && !seen_past_heads {
            return GitRefParseOutcome::NeedMore;
        }
        if truncated && !seen_past_heads {
            return GitRefParseOutcome::Complete(None);
        }

        if !want_default {
            return GitRefParseOutcome::Complete(None);
        }

        let main = main_oid.map(|commit_sha| ProbedGitRef {
            branch: "main".to_string(),
            commit_sha,
            from_head_symref: false,
        });
        let master = master_oid.map(|commit_sha| ProbedGitRef {
            branch: "master".to_string(),
            commit_sha,
            from_head_symref: false,
        });

        GitRefParseOutcome::Complete(main.or(master))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packet(payload: &str) -> Vec<u8> {
        format!("{:04x}{payload}", payload.len() + 4).into_bytes()
    }

    #[test]
    fn discovers_custom_default_branch_across_partial_packets() {
        let oid = "a".repeat(40);
        let data = packet(&format!("{oid} HEAD\0symref=HEAD:refs/heads/develop\n"));
        assert!(matches!(
            SkillService::parse_git_info_refs(&data[..data.len() - 1], "HEAD", false),
            GitRefParseOutcome::NeedMore
        ));
        let GitRefParseOutcome::Complete(Some(reference)) =
            SkillService::parse_git_info_refs(&data, "HEAD", false)
        else {
            panic!("missing default branch");
        };
        assert_eq!(reference.branch, "develop");
        assert_eq!(reference.commit_sha, oid);
        assert!(reference.from_head_symref);
    }

    #[test]
    fn explicit_branch_does_not_fall_back_to_main() {
        let data = packet(&format!("{} refs/heads/main\n", "a".repeat(40)));
        assert!(matches!(
            SkillService::parse_git_info_refs(&data, "release", true),
            GitRefParseOutcome::Complete(None)
        ));
        let GitRefParseOutcome::Complete(Some(reference)) =
            SkillService::parse_git_info_refs(&data, "", true)
        else {
            panic!("missing main fallback");
        };
        assert_eq!(reference.branch, "main");
    }

    #[test]
    fn truncated_advertisement_cannot_pin_an_archive() {
        let mut data = packet(&format!("{} refs/heads/main\n", "a".repeat(40)));
        data.pop();
        assert!(matches!(
            SkillService::parse_git_info_refs(&data, "HEAD", true),
            GitRefParseOutcome::Complete(None)
        ));
    }
}
