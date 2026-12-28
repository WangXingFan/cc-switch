import { useState, type ReactNode } from "react";
import {
  closestCenter,
  DndContext,
  type DndContextProps,
  type DragEndEvent,
} from "@dnd-kit/core";
import { arrayMove, SortableContext, useSortable } from "@dnd-kit/sortable";
import { CSS } from "@dnd-kit/utilities";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  Check,
  Folder,
  FolderInput,
  FolderPlus,
  GripVertical,
  Pencil,
  Trash2,
} from "lucide-react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import { ConfirmDialog } from "@/components/ConfirmDialog";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { providersApi, type ProviderGroup } from "@/lib/api/providers";
import type { AppId } from "@/lib/api";
import { cn } from "@/lib/utils";
import type { Provider } from "@/types";
import { extractErrorMessage } from "@/utils/errorUtils";

function SortableGroup({
  name,
  className,
  disabled,
  children,
}: {
  name: string;
  className: string;
  disabled: boolean;
  children: ReactNode;
}) {
  const { t } = useTranslation();
  const {
    attributes,
    listeners,
    setNodeRef,
    setActivatorNodeRef,
    transform,
    transition,
    isDragging,
  } = useSortable({ id: name, disabled });

  return (
    <div
      ref={setNodeRef}
      onPointerDown={listeners?.onPointerDown}
      style={{ transform: CSS.Translate.toString(transform), transition }}
      className={cn(
        className,
        "touch-none select-none",
        isDragging && "relative z-10 bg-background shadow-md ring-1 ring-ring/30",
      )}
    >
      <button
        ref={setActivatorNodeRef}
        type="button"
        {...attributes}
        onKeyDown={listeners?.onKeyDown}
        aria-label={`${t("provider.dragHandle")} ${name}`}
        title={t("provider.dragToReorder")}
        className="flex h-full cursor-grab items-center rounded pl-1.5 pr-1 opacity-50 hover:opacity-100 focus-visible:ring-2 focus-visible:ring-ring active:cursor-grabbing"
      >
        <GripVertical className="size-3.5" />
      </button>
      {children}
    </div>
  );
}

// null shows everything, an empty name selects providers without a group.
export function useProviderGroups(
  app: AppId,
  providers: Provider[],
  sensors: DndContextProps["sensors"],
) {
  const { t } = useTranslation();
  const client = useQueryClient();
  const queryKey = ["providerGroups", app];
  const query = useQuery({
    queryKey,
    queryFn: () => providersApi.getGroups(app),
  });
  const groups = query.data ?? [];
  const [selected, select] = useState<string | null>(null);
  const [draft, setDraft] = useState<ProviderGroup | null>(null);
  const [original, setOriginal] = useState<string | null>(null);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const save = useMutation({
    mutationFn: (next: ProviderGroup[]) => providersApi.saveGroups(app, next),
    onSuccess: (_, next) => client.setQueryData(queryKey, next),
    onError: (error) => toast.error(extractErrorMessage(error)),
  });
  const memberships = new Map<string, string>();
  for (const group of groups) {
    for (const id of group.providerIds) memberships.set(id, group.name);
  }
  const groupOf = (id: string) => memberships.get(id) ?? "";
  const current = groups.find((group) => group.name === selected);
  const active = selected === "" ? "" : (current?.name ?? null);
  const visible =
    active === null
      ? providers
      : providers.filter((p) => groupOf(p.id) === active);
  const ungrouped = t("provider.groups.ungrouped");
  const all = t("provider.groups.all");
  const open = (group?: ProviderGroup, id?: string) => {
    setOriginal(group?.name ?? null);
    setDraft(group ?? { name: "", providerIds: id ? [id] : [] });
  };
  const close = () => {
    setDraft(null);
    setConfirmDelete(false);
  };
  const name = draft?.name.trim() ?? "";
  const duplicate = [
    all,
    ungrouped,
    ...groups.filter((g) => g.name !== original).map((g) => g.name),
  ].some((other) => other.toLowerCase() === name.toLowerCase());
  const submit = () => {
    if (!draft || !name || duplicate || save.isPending) return;
    const members = new Set(draft.providerIds);
    const updated = { name, providerIds: draft.providerIds };
    const next = groups.map((g) =>
      g.name === original
        ? updated
        : {
            ...g,
            providerIds: g.providerIds.filter((id) => !members.has(id)),
          },
    );
    if (!original) next.push(updated);
    save.mutate(next, {
      onSuccess: () => {
        select(name);
        close();
      },
    });
  };
  const move = (id: string, target: string) => {
    if (target === groupOf(id)) return;
    save.mutate(
      groups.map((group) => ({
        ...group,
        providerIds:
          group.name === target
            ? [...group.providerIds, id]
            : group.providerIds.filter((member) => member !== id),
      })),
    );
  };
  const menuFor = (provider: Provider) => {
    if (!query.isSuccess) return null;
    const group = groupOf(provider.id);
    const label = t("provider.groups.move", { name: provider.name });
    return (
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <button
            type="button"
            aria-label={label}
            title={label}
            disabled={save.isPending}
            className={cn(
              "inline-flex h-6 max-w-32 items-center gap-1 rounded-md px-1.5 text-xs text-muted-foreground transition-colors hover:bg-muted hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring data-[state=open]:bg-muted",
              (!group || active === group) &&
                "opacity-0 group-hover:opacity-100 focus-visible:opacity-100 data-[state=open]:opacity-100",
            )}
          >
            {group && active !== group ? (
              <>
                <Folder className="size-3.5 shrink-0" />
                <span className="truncate">{group}</span>
              </>
            ) : (
              <FolderInput className="size-4" />
            )}
          </button>
        </DropdownMenuTrigger>
        <DropdownMenuContent
          align="start"
          className="max-h-72 w-52 overflow-y-auto"
        >
          <DropdownMenuLabel>{t("provider.groups.title")}</DropdownMenuLabel>
          {["", ...groups.map((g) => g.name)].map((target) => (
            <DropdownMenuItem
              key={target}
              onSelect={() => move(provider.id, target)}
            >
              <span className="truncate">{target || ungrouped}</span>
              {target === group && (
                <Check className="ml-auto size-4 text-emerald-500" />
              )}
            </DropdownMenuItem>
          ))}
          <DropdownMenuSeparator />
          <DropdownMenuItem onSelect={() => open(undefined, provider.id)}>
            <FolderPlus className="size-4" />
            {t("provider.groups.create")}
          </DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
    );
  };
  const reorder = ({ active, over }: DragEndEvent) => {
    if (!over || active.id === over.id || save.isPending) return;
    const from = groups.findIndex((group) => group.name === active.id);
    const to = groups.findIndex((group) => group.name === over.id);
    if (from < 0 || to < 0) return;
    save.mutate(arrayMove(groups, from, to));
  };
  const filter = (id: string | null) => {
    const sortable = !!id && groups.length > 1;
    const className = cn(
      "flex h-8 min-w-0 items-center rounded-lg text-sm transition-colors",
      active === id
        ? "bg-emerald-500/10 font-medium text-emerald-700 dark:text-emerald-300"
        : "text-muted-foreground hover:bg-muted hover:text-foreground",
    );
    const button = (
      <button
        key={id}
        type="button"
        aria-pressed={active === id}
        onClick={() => select(id)}
        className={cn(
          "flex h-full min-w-0 items-center gap-1.5 rounded-lg pr-3 focus-visible:ring-2 focus-visible:ring-ring",
          sortable ? "cursor-grab active:cursor-grabbing" : [className, "pl-3"],
        )}
      >
        <span className="max-w-44 truncate" title={id || undefined}>
          {id === null ? all : id || ungrouped}
        </span>
        <span className="text-xs tabular-nums opacity-75">
          {id === null
            ? providers.length
            : providers.filter((p) => groupOf(p.id) === id).length}
        </span>
      </button>
    );
    return sortable ? (
      <SortableGroup
        key={id}
        name={id}
        className={className}
        disabled={save.isPending}
      >
        {button}
      </SortableGroup>
    ) : (
      button
    );
  };
  const toolbar = (
    <div className="flex items-start justify-between gap-2">
      <div
        role="group"
        aria-label={t("provider.groups.title")}
        className="flex min-w-0 flex-wrap gap-1"
      >
        {filter(null)}
        <DndContext
          sensors={sensors}
          collisionDetection={closestCenter}
          onDragEnd={reorder}
        >
          <SortableContext items={groups.map((group) => group.name)}>
            {groups.map((group) => filter(group.name))}
          </SortableContext>
        </DndContext>
        {groups.length > 0 && filter("")}
      </div>
      <div className="flex shrink-0 items-center gap-1">
        {current && (
          <Button
            variant="ghost"
            size="sm"
            onClick={() => open(current)}
            className="gap-1.5 text-muted-foreground"
          >
            <Pencil className="size-3.5" />
            {t("provider.groups.edit")}
          </Button>
        )}
        {query.isError ? (
          <Button variant="ghost" size="sm" onClick={() => query.refetch()}>
            {t("common.retry")}
          </Button>
        ) : (
          <Button
            variant="ghost"
            size="sm"
            disabled={!query.isSuccess || save.isPending}
            onClick={() => open()}
            className="gap-1.5 text-muted-foreground"
          >
            <FolderPlus className="size-4" />
            {t("provider.groups.create")}
          </Button>
        )}
      </div>
      {draft && (
        <Dialog
          open
          onOpenChange={(value) => {
            if (!value && !save.isPending) close();
          }}
        >
          <DialogContent className="max-w-md">
            <DialogHeader>
              <DialogTitle>
                {t(
                  original ? "provider.groups.edit" : "provider.groups.create",
                )}
              </DialogTitle>
              <DialogDescription>{t("provider.groups.hint")}</DialogDescription>
            </DialogHeader>
            <form
              className="flex min-h-0 flex-col"
              onSubmit={(event) => {
                event.preventDefault();
                submit();
              }}
            >
              <div className="space-y-2 px-6 pt-4">
                <Label htmlFor="provider-group-name">
                  {t("provider.groups.name")}
                </Label>
                <Input
                  id="provider-group-name"
                  autoFocus
                  value={draft.name}
                  onChange={(e) => setDraft({ ...draft, name: e.target.value })}
                />
                {duplicate && (
                  <p role="alert" className="text-xs text-destructive">
                    {t("provider.groups.duplicate")}
                  </p>
                )}
              </div>
              <div className="mx-6 my-4 max-h-[42vh] min-h-0 overflow-y-auto rounded-xl border border-border">
                {providers.map((provider) => {
                  const id = provider.id;
                  const checked = draft.providerIds.includes(id);
                  return (
                    <label
                      key={id}
                      className={cn(
                        "flex cursor-pointer items-center gap-3 px-3 py-2.5 text-sm hover:bg-muted/60",
                        checked && "bg-emerald-500/5",
                      )}
                    >
                      <Checkbox
                        checked={checked}
                        aria-label={provider.name}
                        onCheckedChange={(value) =>
                          setDraft({
                            ...draft,
                            providerIds: value
                              ? [...draft.providerIds, id]
                              : draft.providerIds.filter(
                                  (member) => member !== id,
                                ),
                          })
                        }
                      />
                      <span className="truncate">{provider.name}</span>
                      {groupOf(id) && groupOf(id) !== original && (
                        <span className="ml-auto max-w-28 truncate text-xs text-muted-foreground">
                          {groupOf(id)}
                        </span>
                      )}
                    </label>
                  );
                })}
              </div>
              <DialogFooter>
                {original && (
                  <Button
                    type="button"
                    variant="ghost"
                    className="mr-auto gap-1.5 text-destructive"
                    disabled={save.isPending}
                    onClick={() => setConfirmDelete(true)}
                  >
                    <Trash2 className="size-4" />
                    {t("provider.groups.remove")}
                  </Button>
                )}
                <Button
                  type="button"
                  variant="outline"
                  onClick={close}
                  disabled={save.isPending}
                >
                  {t("common.cancel")}
                </Button>
                <Button
                  type="submit"
                  disabled={!name || duplicate || save.isPending}
                >
                  {t("common.save")}
                </Button>
              </DialogFooter>
            </form>
          </DialogContent>
        </Dialog>
      )}
      <ConfirmDialog
        isOpen={confirmDelete}
        title={t("provider.groups.remove")}
        message={t("provider.groups.confirm", { name: original })}
        pending={save.isPending}
        onCancel={() => setConfirmDelete(false)}
        onConfirm={() =>
          save.mutate(
            groups.filter((g) => g.name !== original),
            {
              onSuccess: () => {
                select(null);
                close();
              },
            },
          )
        }
      />
    </div>
  );
  return { visible, toolbar, menuFor };
}
