import { useMemo, useRef, useState } from "react";
import {
  Eye,
  EyeOff,
  FileJson,
  FolderGit2,
  Pencil,
  Plus,
  Search,
  ShieldAlert,
  Trash2,
  Upload,
} from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, Input, Switch, Textarea } from "@/components/ui/primitives";
import { Modal } from "@/components/ui/modal";
import {
  CATEGORY_META,
  cn,
  formatRelativeTime,
  maskSecret,
  slugify,
} from "@/lib/utils";
import type {
  ProfileCategory,
  ProjectBinding,
  SecretField,
  SecretFieldKind,
  SecretProfile,
} from "@/types/fork";

interface VaultViewProps {
  profiles: SecretProfile[];
  projects: ProjectBinding[];
  onUpsertProfile: (profile: SecretProfile, isNew: boolean) => void;
  onDeleteProfile: (id: string) => void;
  onImportSamples?: () => void;
}

const TEMPLATES: {
  key: string;
  label: string;
  category: ProfileCategory;
  name: string;
  slug: string;
  fields: SecretField[];
}[] = [
  {
    key: "shopify",
    label: "Shopify Admin",
    category: "shopify",
    name: "新 Shopify 店铺",
    slug: "shopify-new",
    fields: [
      { key: "domain", label: "店铺域名", kind: "text", value: "" },
      { key: "admin_token", label: "Admin Access Token", kind: "secret", value: "" },
      { key: "api_version", label: "API 版本", kind: "text", value: "2026-10" },
    ],
  },
  {
    key: "google-sa",
    label: "Google Service Account",
    category: "google",
    name: "新 Google 服务账号",
    slug: "google-sa-new",
    fields: [
      { key: "property_id", label: "Property ID / Site URL", kind: "text", value: "" },
      {
        key: "service_account_json",
        label: "Service Account JSON",
        kind: "file",
        value: "",
        fileName: "",
      },
    ],
  },
  {
    key: "api-key",
    label: "通用 API Key",
    category: "ai",
    name: "新 API 服务",
    slug: "api-new",
    fields: [{ key: "api_key", label: "API Key", kind: "secret", value: "" }],
  },
  {
    key: "custom",
    label: "自定义",
    category: "custom",
    name: "",
    slug: "",
    fields: [{ key: "token", label: "凭证值", kind: "secret", value: "" }],
  },
];

export function VaultView({
  profiles,
  projects,
  onUpsertProfile,
  onDeleteProfile,
  onImportSamples,
}: VaultViewProps) {
  const [category, setCategory] = useState<ProfileCategory | "all">("all");
  const [query, setQuery] = useState("");
  const [revealed, setRevealed] = useState<Record<string, boolean>>({});
  const [editing, setEditing] = useState<{ profile: SecretProfile | null; open: boolean }>({
    profile: null,
    open: false,
  });

  const boundCountByProfile = useMemo(() => {
    const map = new Map<string, string[]>();
    for (const proj of projects) {
      for (const b of proj.bindings) {
        const list = map.get(b.profileId) ?? [];
        if (!list.includes(proj.name)) list.push(proj.name);
        map.set(b.profileId, list);
      }
    }
    return map;
  }, [projects]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return profiles.filter((p) => {
      if (category !== "all" && p.category !== category) return false;
      if (!q) return true;
      return (
        p.name.toLowerCase().includes(q) ||
        p.slug.toLowerCase().includes(q) ||
        (p.description ?? "").toLowerCase().includes(q) ||
        p.fields.some((f) => f.key.toLowerCase().includes(q))
      );
    });
  }, [profiles, category, query]);

  const toggleReveal = (fieldKeyId: string) => {
    setRevealed((prev) => ({ ...prev, [fieldKeyId]: !prev[fieldKeyId] }));
  };

  return (
    <div className="flex h-full flex-col">
      <header className="flex items-center justify-between gap-4 border-b border-zinc-200/80 bg-white px-7 pt-1 pb-4">
        <h1 className="text-[18px] font-semibold tracking-tight text-zinc-900">
          凭证库
        </h1>
        <div className="flex items-center gap-2.5">
          <div className="relative w-56">
            <Search className="pointer-events-none absolute left-2.5 top-2 h-4 w-4 text-zinc-400" />
            <Input
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="搜索凭证..."
              className="pl-8"
            />
          </div>
          <Button onClick={() => setEditing({ profile: null, open: true })}>
            <Plus className="h-3.5 w-3.5" />
            新建凭证包
          </Button>
        </div>
      </header>

      <div className="flex-1 overflow-y-auto px-7 py-5">
        <div className="mb-4 flex flex-wrap items-center gap-1.5">
          {(["all", "shopify", "google", "ai", "ads", "custom"] as const).map((cat) => {
            const active = category === cat;
            const label = cat === "all" ? "全部" : CATEGORY_META[cat].label;
            const count =
              cat === "all"
                ? profiles.length
                : profiles.filter((p) => p.category === cat).length;
            return (
              <button
                key={cat}
                type="button"
                onClick={() => setCategory(cat)}
                className={cn(
                  "inline-flex items-center gap-1.5 rounded-lg border px-2.5 py-1 text-xs font-medium transition-colors cursor-pointer",
                  active
                    ? "border-zinc-900 bg-zinc-900 text-white"
                    : "border-zinc-200 bg-white text-zinc-600 hover:bg-zinc-50 hover:text-zinc-900",
                )}
              >
                <span>{label}</span>
                <span
                  className={cn(
                    "tabular-nums text-[11px]",
                    active ? "text-zinc-300" : "text-zinc-400",
                  )}
                >
                  {count}
                </span>
              </button>
            );
          })}
        </div>

        {filtered.length === 0 ? (
          <Card className="flex flex-col items-center justify-center gap-3 py-16 text-center">
            <p className="text-sm font-medium text-zinc-500">
              {profiles.length === 0 ? "暂无凭证包" : "无匹配凭证"}
            </p>
            {profiles.length === 0 && (
              <div className="flex items-center gap-2">
                <Button
                  size="sm"
                  onClick={() => setEditing({ profile: null, open: true })}
                >
                  <Plus className="h-3.5 w-3.5" />
                  新建凭证包
                </Button>
                {onImportSamples && (
                  <Button variant="outline" size="sm" onClick={onImportSamples}>
                    载入示例
                  </Button>
                )}
              </div>
            )}
          </Card>
        ) : (
          <div className="grid grid-cols-1 gap-3.5 xl:grid-cols-2">
            {filtered.map((profile) => {
              const meta = CATEGORY_META[profile.category];
              const boundProjects = boundCountByProfile.get(profile.id) ?? [];
              return (
                <Card
                  key={profile.id}
                  className="flex flex-col overflow-hidden transition-shadow hover:shadow-[0_4px_14px_rgba(0,0,0,0.05)]"
                >
                  <div className="flex items-start justify-between gap-3 px-4 pt-4 pb-3">
                    <div className="min-w-0">
                      <div className="flex flex-wrap items-center gap-2">
                        <h3 className="text-[14px] font-semibold text-zinc-900">
                          {profile.name}
                        </h3>
                        <span
                          className={cn(
                            "inline-flex items-center gap-1 rounded-md border px-1.5 py-0.5 text-[11px] font-medium",
                            meta.badgeClass,
                          )}
                        >
                          <span className={cn("h-1.5 w-1.5 rounded-full", meta.dotClass)} />
                          {meta.label}
                        </span>
                        {profile.highSensitivity && (
                          <Badge variant="amber">
                            <ShieldAlert className="h-3 w-3" />
                            高敏
                          </Badge>
                        )}
                      </div>
                      <div className="mt-1 flex items-center gap-2 text-xs text-zinc-400">
                        <code className="rounded bg-zinc-100 px-1.5 py-0.5 font-mono text-[11px] text-zinc-600">
                          {profile.slug}
                        </code>
                        <span>·</span>
                        <span>更新于 {formatRelativeTime(profile.updatedAt)}</span>
                      </div>
                    </div>

                    <div className="flex items-center gap-1">
                      <Button
                        variant="ghost"
                        size="icon-sm"
                        title="编辑"
                        onClick={() => setEditing({ profile, open: true })}
                      >
                        <Pencil className="h-3.5 w-3.5" />
                      </Button>
                      <Button
                        variant="ghost"
                        size="icon-sm"
                        title="删除"
                        className="hover:bg-rose-50 hover:text-rose-600"
                        onClick={() => onDeleteProfile(profile.id)}
                      >
                        <Trash2 className="h-3.5 w-3.5" />
                      </Button>
                    </div>
                  </div>

                  {profile.description && (
                    <p className="px-4 pb-3 text-xs text-zinc-500">
                      {profile.description}
                    </p>
                  )}

                  <div className="mx-4 divide-y divide-zinc-100 rounded-lg border border-zinc-200/70 bg-zinc-50/60">
                    {profile.fields.map((field) => {
                      const revealKey = `${profile.id}:${field.key}`;
                      const isShown = !!revealed[revealKey];
                      return (
                        <div
                          key={field.key}
                          className="flex items-center justify-between gap-3 px-3 py-2 text-xs"
                        >
                          <div className="flex min-w-0 items-center gap-2">
                            {field.kind === "file" && (
                              <FileJson className="h-3.5 w-3.5 shrink-0 text-sky-600" />
                            )}
                            <span className="font-mono text-[11px] font-medium text-zinc-600">
                              {field.key}
                            </span>
                          </div>
                          <div className="flex min-w-0 items-center gap-1.5">
                            {field.kind === "file" ? (
                              <span className="truncate font-mono text-[11px] text-sky-700">
                                {field.fileName || "service-account.json"}
                              </span>
                            ) : (
                              <span className="truncate font-mono text-[11px] text-zinc-800">
                                {field.kind === "secret" && !isShown
                                  ? maskSecret(field.value)
                                  : field.value}
                              </span>
                            )}
                            {field.kind === "secret" && (
                              <button
                                type="button"
                                onClick={() => toggleReveal(revealKey)}
                                className="rounded p-1 text-zinc-400 transition-colors hover:bg-zinc-200/60 hover:text-zinc-700 cursor-pointer"
                                title={isShown ? "隐藏明文" : "临时查看"}
                              >
                                {isShown ? (
                                  <EyeOff className="h-3 w-3" />
                                ) : (
                                  <Eye className="h-3 w-3" />
                                )}
                              </button>
                            )}
                          </div>
                        </div>
                      );
                    })}
                  </div>

                  <div className="mt-auto flex items-center justify-between px-4 py-3 text-xs text-zinc-500">
                    <div className="flex min-w-0 items-center gap-1.5">
                      <FolderGit2 className="h-3.5 w-3.5 shrink-0 text-zinc-400" />
                      {boundProjects.length > 0 ? (
                        <span className="truncate">
                          已绑定 <strong className="font-medium text-zinc-800">{boundProjects.length}</strong> 个项目：
                          {boundProjects.join("、")}
                        </span>
                      ) : (
                        <span className="text-zinc-400">暂未绑定项目</span>
                      )}
                    </div>
                    <span className="shrink-0 font-mono text-[11px] text-zinc-400">
                      v{profile.version}
                    </span>
                  </div>
                </Card>
              );
            })}
          </div>
        )}
      </div>

      <ProfileEditorModal
        open={editing.open}
        initial={editing.profile}
        onClose={() => setEditing({ profile: null, open: false })}
        onSave={(profile, isNew) => {
          onUpsertProfile(profile, isNew);
          setEditing({ profile: null, open: false });
        }}
      />
    </div>
  );
}

function ProfileEditorModal({
  open,
  initial,
  onClose,
  onSave,
}: {
  open: boolean;
  initial: SecretProfile | null;
  onClose: () => void;
  onSave: (profile: SecretProfile, isNew: boolean) => void;
}) {
  const isNew = !initial;
  const [name, setName] = useState(initial?.name ?? "");
  const [slug, setSlug] = useState(initial?.slug ?? "");
  const [category, setCategory] = useState<ProfileCategory>(initial?.category ?? "shopify");
  const [description, setDescription] = useState(initial?.description ?? "");
  const [highSensitivity, setHighSensitivity] = useState(initial?.highSensitivity ?? false);
  const [fields, setFields] = useState<SecretField[]>(
    initial?.fields ?? TEMPLATES[0].fields.map((f) => ({ ...f })),
  );
  const [dragOver, setDragOver] = useState(false);
  const [jsonMeta, setJsonMeta] = useState<string | null>(null);
  const fileInputRef = useRef<HTMLInputElement | null>(null);

  // Sync state when modal re-opens for another item
  const [lastKey, setLastKey] = useState<string>("");
  const currentKey = `${open}:${initial?.id ?? "new"}`;
  if (currentKey !== lastKey) {
    setLastKey(currentKey);
    setName(initial?.name ?? "");
    setSlug(initial?.slug ?? "");
    setCategory(initial?.category ?? "shopify");
    setDescription(initial?.description ?? "");
    setHighSensitivity(initial?.highSensitivity ?? false);
    setFields(
      initial?.fields
        ? initial.fields.map((f) => ({ ...f }))
        : TEMPLATES[0].fields.map((f) => ({ ...f })),
    );
    setJsonMeta(null);
  }

  const applyTemplate = (tplKey: string) => {
    const tpl = TEMPLATES.find((t) => t.key === tplKey);
    if (!tpl) return;
    setCategory(tpl.category);
    setName(tpl.name);
    setSlug(tpl.slug);
    setFields(tpl.fields.map((f) => ({ ...f })));
    setJsonMeta(null);
  };

  const handleJsonFile = (file: File) => {
    const reader = new FileReader();
    reader.onload = () => {
      const content = String(reader.result ?? "");
      let meta = `已读取 ${file.name}`;
      try {
        const parsed = JSON.parse(content) as {
          project_id?: string;
          client_email?: string;
        };
        if (parsed.project_id || parsed.client_email) {
          meta = `已识别项目 ${parsed.project_id ?? "-"} · ${parsed.client_email ?? ""}`;
        }
      } catch {
        meta = `已载入 ${file.name}（非标准 JSON，按原始凭证文件保存）`;
      }
      setJsonMeta(meta);
      setFields((prev) => {
        const idx = prev.findIndex((f) => f.kind === "file");
        if (idx >= 0) {
          return prev.map((f, i) =>
            i === idx ? { ...f, value: content, fileName: file.name } : f,
          );
        }
        return [
          ...prev,
          {
            key: "service_account_json",
            label: "Service Account JSON",
            kind: "file",
            fileName: file.name,
            value: content,
          },
        ];
      });
    };
    reader.readAsText(file);
  };

  const updateField = (idx: number, patch: Partial<SecretField>) => {
    setFields((prev) => prev.map((f, i) => (i === idx ? { ...f, ...patch } : f)));
  };

  const addField = () => {
    setFields((prev) => [
      ...prev,
      { key: `field_${prev.length + 1}`, label: "新字段", kind: "secret", value: "" },
    ]);
  };

  const removeField = (idx: number) => {
    setFields((prev) => prev.filter((_, i) => i !== idx));
  };

  const canSave = name.trim().length > 0 && slug.trim().length > 0 && fields.length > 0;

  const submit = () => {
    if (!canSave) return;
    onSave(
      {
        id: initial?.id ?? `prof-${crypto.randomUUID()}`,
        slug: slug.trim(),
        name: name.trim(),
        category,
        description: description.trim() || undefined,
        fields: fields.filter((f) => f.key.trim().length > 0),
        highSensitivity,
        updatedAt: new Date().toISOString(),
        version: initial ? initial.version + 1 : 1,
      },
      isNew,
    );
  };

  return (
    <Modal
      open={open}
      onClose={onClose}
      title={isNew ? "新建凭证包" : `编辑 · ${initial?.name}`}
      maxWidth="max-w-xl"
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            取消
          </Button>
          <Button onClick={submit} disabled={!canSave}>
            {isNew ? "保存凭证包" : "保存更新"}
          </Button>
        </>
      }
    >
      <div className="space-y-4">
        {isNew && (
          <div>
            <p className="mb-1.5 text-xs font-medium text-zinc-600">常用模板</p>
            <div className="flex flex-wrap gap-1.5">
              {TEMPLATES.map((tpl) => (
                <button
                  key={tpl.key}
                  type="button"
                  onClick={() => applyTemplate(tpl.key)}
                  className="rounded-lg border border-zinc-200 bg-zinc-50 px-2.5 py-1 text-xs font-medium text-zinc-700 transition-colors hover:border-zinc-300 hover:bg-white cursor-pointer"
                >
                  {tpl.label}
                </button>
              ))}
            </div>
          </div>
        )}

        <div className="grid grid-cols-2 gap-3">
          <div>
            <label className="mb-1 block text-xs font-medium text-zinc-600">
              显示名称
            </label>
            <Input
              value={name}
              onChange={(e) => {
                setName(e.target.value);
                if (isNew && !slug) setSlug(slugify(e.target.value));
              }}
              placeholder="例如：主站 Shopify Admin"
            />
          </div>
          <div>
            <label className="mb-1 block text-xs font-medium text-zinc-600">
              标识（fork.toml 引用）
            </label>
            <Input
              value={slug}
              onChange={(e) => setSlug(e.target.value)}
              placeholder="shopify-main"
              className="font-mono text-xs"
            />
          </div>
        </div>

        <div className="grid grid-cols-2 gap-3">
          <div>
            <label className="mb-1 block text-xs font-medium text-zinc-600">
              分类
            </label>
            <select
              value={category}
              onChange={(e) => setCategory(e.target.value as ProfileCategory)}
              className="h-8 w-full rounded-lg border border-zinc-200 bg-white px-2.5 text-[13px] text-zinc-900 focus:border-zinc-400 focus:outline-none"
            >
              {Object.entries(CATEGORY_META).map(([key, meta]) => (
                <option key={key} value={key}>
                  {meta.label}
                </option>
              ))}
            </select>
          </div>
          <div className="flex items-end pb-1">
            <div className="flex w-full items-center justify-between rounded-lg border border-zinc-200/80 bg-zinc-50 px-3 py-1.5">
              <span className="text-xs text-zinc-700">高敏凭证</span>
              <Switch
                checked={highSensitivity}
                onCheckedChange={setHighSensitivity}
              />
            </div>
          </div>
        </div>

        <div>
          <label className="mb-1 block text-xs font-medium text-zinc-600">
            备注说明（可选）
          </label>
          <Textarea
            rows={2}
            value={description}
            onChange={(e) => setDescription(e.target.value)}
            placeholder="备注..."
          />
        </div>

        {/* JSON Dropzone for Google Service Account / file credentials */}
        <div
          onDragOver={(e) => {
            e.preventDefault();
            setDragOver(true);
          }}
          onDragLeave={() => setDragOver(false)}
          onDrop={(e) => {
            e.preventDefault();
            setDragOver(false);
            const f = e.dataTransfer.files?.[0];
            if (f) handleJsonFile(f);
          }}
          onClick={() => fileInputRef.current?.click()}
          className={cn(
            "flex cursor-pointer items-center gap-3 rounded-xl border border-dashed px-4 py-3 transition-colors",
            dragOver
              ? "border-zinc-900 bg-zinc-100"
              : "border-zinc-300 bg-zinc-50/60 hover:border-zinc-400 hover:bg-zinc-50",
          )}
        >
          <input
            ref={fileInputRef}
            type="file"
            accept=".json,application/json"
            className="hidden"
            onChange={(e) => {
              const f = e.target.files?.[0];
              if (f) handleJsonFile(f);
            }}
          />
          <div className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg border border-zinc-200 bg-white text-zinc-600">
            <Upload className="h-4 w-4" />
          </div>
          <div className="min-w-0">
            <p className="text-xs font-medium text-zinc-800">
              拖入或选择 .json 文件
            </p>
            {jsonMeta && (
              <p className="truncate text-[11px] text-zinc-500">{jsonMeta}</p>
            )}
          </div>
        </div>

        {/* Fields */}
        <div>
          <div className="mb-2 flex items-center justify-between">
            <p className="text-xs font-medium text-zinc-600">字段列表</p>
            <Button variant="ghost" size="sm" onClick={addField}>
              <Plus className="h-3 w-3" />
              添加字段
            </Button>
          </div>
          <div className="space-y-2">
            {fields.map((field, idx) => (
              <div
                key={idx}
                className="flex items-center gap-2 rounded-lg border border-zinc-200/80 bg-zinc-50/40 p-2"
              >
                <Input
                  value={field.key}
                  onChange={(e) => updateField(idx, { key: e.target.value })}
                  placeholder="field_key"
                  className="w-36 font-mono text-xs"
                />
                <select
                  value={field.kind}
                  onChange={(e) =>
                    updateField(idx, { kind: e.target.value as SecretFieldKind })
                  }
                  className="h-8 rounded-lg border border-zinc-200 bg-white px-2 text-xs text-zinc-700 focus:outline-none"
                >
                  <option value="text">文本</option>
                  <option value="secret">密钥</option>
                  <option value="file">文件</option>
                </select>
                <Input
                  type={field.kind === "secret" ? "password" : "text"}
                  value={field.kind === "file" ? field.fileName ?? "" : field.value}
                  onChange={(e) =>
                    field.kind === "file"
                      ? updateField(idx, { fileName: e.target.value })
                      : updateField(idx, { value: e.target.value })
                  }
                  placeholder={field.kind === "file" ? "拖入上方 JSON" : "值"}
                  className="flex-1 font-mono text-xs"
                />
                <Button
                  variant="ghost"
                  size="icon-sm"
                  onClick={() => removeField(idx)}
                  disabled={fields.length <= 1}
                  className="text-zinc-400 hover:bg-rose-50 hover:text-rose-600"
                >
                  <Trash2 className="h-3.5 w-3.5" />
                </Button>
              </div>
            ))}
          </div>
        </div>
      </div>
    </Modal>
  );
}
