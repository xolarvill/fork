import type {
  ActivityEntry,
  MockScenario,
  ProjectBinding,
  SecretProfile,
  SkillClient,
  VaultSettings,
} from "@/types/fork";

const minsAgo = (m: number) => new Date(Date.now() - m * 60_000).toISOString();
const hoursAgo = (h: number) => new Date(Date.now() - h * 3_600_000).toISOString();
const daysAgo = (d: number) => new Date(Date.now() - d * 86_400_000).toISOString();

export const INITIAL_PROFILES: SecretProfile[] = [
  {
    id: "prof-shopify-main",
    slug: "shopify-main",
    name: "主站 Shopify Admin",
    category: "shopify",
    fields: [
      {
        key: "domain",
        label: "店铺域名",
        kind: "text",
        value: "aurora-living.myshopify.com",
      },
      {
        key: "admin_token",
        label: "Admin Access Token",
        kind: "secret",
        value: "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",
      },
      {
        key: "api_version",
        label: "API 版本",
        kind: "text",
        value: "2026-10",
      },
    ],
    highSensitivity: false,
    updatedAt: daysAgo(2),
    version: 3,
  },
  {
    id: "prof-shopify-test",
    slug: "shopify-test",
    name: "测试站 Shopify Admin",
    category: "shopify",
    fields: [
      {
        key: "domain",
        label: "店铺域名",
        kind: "text",
        value: "aurora-staging.myshopify.com",
      },
      {
        key: "admin_token",
        label: "Admin Access Token",
        kind: "secret",
        value: "shpat_test_11223344556677889900aabbccdd",
      },
      {
        key: "api_version",
        label: "API 版本",
        kind: "text",
        value: "2026-10",
      },
    ],
    highSensitivity: false,
    updatedAt: daysAgo(6),
    version: 1,
  },
  {
    id: "prof-ga4-main",
    slug: "ga4-main",
    name: "主站 GA4 分析",
    category: "google",
    fields: [
      {
        key: "property_id",
        label: "GA4 Property ID",
        kind: "text",
        value: "418293045",
      },
      {
        key: "service_account_json",
        label: "Service Account JSON",
        kind: "file",
        fileName: "ga4-prod-sa.json",
        value:
          '{"type":"service_account","project_id":"aurora-analytics-prod","client_email":"ga4-reader@aurora-analytics-prod.iam.gserviceaccount.com","private_key":"[REDACTED_DEMO_KEY]"}',
      },
    ],
    highSensitivity: false,
    updatedAt: daysAgo(4),
    version: 2,
  },
  {
    id: "prof-gsc-main",
    slug: "gsc-main",
    name: "主站 GSC 搜索控制台",
    category: "google",
    fields: [
      {
        key: "site_url",
        label: "站点属性 URL",
        kind: "text",
        value: "sc-domain:auroraliving.com",
      },
      {
        key: "service_account_json",
        label: "Service Account JSON",
        kind: "file",
        fileName: "gsc-prod-sa.json",
        value:
          '{"type":"service_account","project_id":"aurora-seo-prod","client_email":"gsc-reader@aurora-seo-prod.iam.gserviceaccount.com","private_key":"[REDACTED_DEMO_KEY]"}',
      },
    ],
    highSensitivity: false,
    updatedAt: daysAgo(9),
    version: 1,
  },
  {
    id: "prof-openai-main",
    slug: "openai-main",
    name: "OpenAI API",
    category: "ai",
    fields: [
      {
        key: "api_key",
        label: "API Key",
        kind: "secret",
        value: "sk-proj-4kL9mN2pQ7rS8tU1vW3xY5zA6bC0dE2f",
      },
    ],
    highSensitivity: false,
    updatedAt: daysAgo(1),
    version: 4,
  },
  {
    id: "prof-stripe-prod",
    slug: "stripe-prod",
    name: "Stripe Production",
    category: "ads",
    fields: [
      {
        key: "secret_key",
        label: "Secret Key",
        kind: "secret",
        value: "sk_live_51Nx9QpLk2Mn8Rv4Ty6Wz1Bc3Df5Gh7J",
      },
    ],
    highSensitivity: true,
    updatedAt: daysAgo(12),
    version: 1,
  },
];

export const INITIAL_PROJECTS: ProjectBinding[] = [
  {
    id: "proj-seo-audit",
    name: "seo-audit",
    path: "D:\\CODING\\seo-audit",
    status: "active",
    hasLocalEnvCopy: false,
    approvedAt: daysAgo(8),
    lastUsedAt: minsAgo(18),
    bindings: [
      {
        slot: "shopify",
        profileId: "prof-shopify-main",
        mappings: [
          { envVar: "SHOPIFY_DOMAIN", fieldKey: "domain", isFile: false },
          { envVar: "SHOPIFY_TOKEN", fieldKey: "admin_token", isFile: false },
        ],
      },
      {
        slot: "gsc",
        profileId: "prof-gsc-main",
        mappings: [
          { envVar: "GSC_SITE_URL", fieldKey: "site_url", isFile: false },
          {
            envVar: "GSC_CREDENTIALS_FILE",
            fieldKey: "service_account_json",
            isFile: true,
          },
        ],
      },
      {
        slot: "ga4",
        profileId: "prof-ga4-main",
        mappings: [
          { envVar: "GA4_PROPERTY_ID", fieldKey: "property_id", isFile: false },
          {
            envVar: "GOOGLE_APPLICATION_CREDENTIALS",
            fieldKey: "service_account_json",
            isFile: true,
          },
        ],
      },
    ],
  },
  {
    id: "proj-ads-creative",
    name: "ads-creative",
    path: "D:\\CODING\\ads-creative",
    status: "active",
    hasLocalEnvCopy: false,
    approvedAt: daysAgo(3),
    lastUsedAt: hoursAgo(2),
    bindings: [
      {
        slot: "shopify",
        profileId: "prof-shopify-main",
        mappings: [
          { envVar: "SHOP_URL", fieldKey: "domain", isFile: false },
          { envVar: "SHOP_ADMIN_KEY", fieldKey: "admin_token", isFile: false },
        ],
      },
      {
        slot: "openai",
        profileId: "prof-openai-main",
        mappings: [
          { envVar: "OPENAI_API_KEY", fieldKey: "api_key", isFile: false },
        ],
      },
    ],
  },
];

export const INITIAL_ACTIVITIES: ActivityEntry[] = [
  {
    id: "act-1",
    timestamp: minsAgo(18),
    type: "redaction",
    projectName: "seo-audit",
    profileSlugs: ["shopify-main"],
    summary: "python audit.py · 拦截 SHOPIFY_TOKEN",
    redactionCount: 1,
  },
  {
    id: "act-2",
    timestamp: minsAgo(42),
    type: "silent_run",
    projectName: "seo-audit",
    profileSlugs: ["gsc-main", "ga4-main"],
    summary: "python sync_search.py · 挂载 2 个 JSON",
  },
  {
    id: "act-3",
    timestamp: hoursAgo(2),
    type: "silent_run",
    projectName: "ads-creative",
    profileSlugs: ["shopify-main", "openai-main"],
    summary: "pnpm generate:copy",
  },
  {
    id: "act-4",
    timestamp: daysAgo(3),
    type: "approval",
    projectName: "ads-creative",
    profileSlugs: ["shopify-main", "openai-main"],
    summary: "批量绑定 2 项 · Claude Code",
  },
  {
    id: "act-5",
    timestamp: daysAgo(8),
    type: "approval",
    projectName: "seo-audit",
    profileSlugs: ["shopify-main", "gsc-main", "ga4-main"],
    summary: "批量绑定 3 项 · Codex",
  },
];

export const INITIAL_SKILL_CLIENTS: SkillClient[] = [
  {
    id: "claude-code",
    name: "Claude Code",
    subtitle: "已检测到本机配置目录",
    skillPath: "~/.claude/skills/fork/SKILL.md",
    detected: true,
    installed: true,
  },
  {
    id: "codex",
    name: "Codex",
    subtitle: "已检测到本机配置目录",
    skillPath: "~/.codex/skills/fork/SKILL.md",
    detected: true,
    installed: false,
  },
  {
    id: "cursor",
    name: "Cursor",
    subtitle: "未检测到全局目录（可手动安装）",
    skillPath: "~/.cursor/skills/fork/SKILL.md",
    detected: false,
    installed: false,
  },
  {
    id: "antigravity",
    name: "Antigravity",
    subtitle: "已检测到本机配置目录",
    skillPath: "~/.gemini/skills/fork/SKILL.md",
    detected: true,
    installed: true,
  },
];

export const INITIAL_SETTINGS: VaultSettings = {
  autoLockPolicy: "8h",
  biometricEnabled: true,
  launchAtLogin: true,
  closeToTray: true,
  trayIconStyle: "glyph",
  developerMode: false,
};

export const MOCK_SCENARIOS: MockScenario[] = [
  {
    key: "finance-batch",
    label: "finance-report（3 凭证）",
    description: "",
    projectName: "finance-report",
    projectPath: "D:\\CODING\\finance-report",
    sourceLabel: "Claude Code",
    isIncremental: false,
    items: [
      {
        slot: "shopify",
        requestedProfileId: "prof-shopify-main",
        category: "shopify",
        mappings: [
          { envVar: "SHOPIFY_DOMAIN", fieldKey: "domain", isFile: false },
          { envVar: "SHOPIFY_ADMIN_TOKEN", fieldKey: "admin_token", isFile: false },
        ],
      },
      {
        slot: "ga4",
        requestedProfileId: "prof-ga4-main",
        category: "google",
        mappings: [
          { envVar: "GA4_PROPERTY_ID", fieldKey: "property_id", isFile: false },
          {
            envVar: "GOOGLE_APPLICATION_CREDENTIALS",
            fieldKey: "service_account_json",
            isFile: true,
          },
        ],
      },
      {
        slot: "gsc",
        requestedProfileId: "prof-gsc-main",
        category: "google",
        mappings: [
          { envVar: "GSC_SITE_URL", fieldKey: "site_url", isFile: false },
          {
            envVar: "GSC_CREDENTIALS_FILE",
            fieldKey: "service_account_json",
            isFile: true,
          },
        ],
      },
    ],
  },
  {
    key: "seo-incremental",
    label: "seo-audit（增量 +1）",
    description: "",
    projectName: "seo-audit",
    projectPath: "D:\\CODING\\seo-audit",
    sourceLabel: "Codex",
    isIncremental: true,
    items: [
      {
        slot: "openai",
        requestedProfileId: "prof-openai-main",
        category: "ai",
        mappings: [
          { envVar: "OPENAI_API_KEY", fieldKey: "api_key", isFile: false },
        ],
      },
    ],
  },
  {
    key: "billing-sensitive",
    label: "billing-sync（高敏）",
    description: "",
    projectName: "billing-sync",
    projectPath: "D:\\CODING\\billing-sync",
    sourceLabel: "Antigravity",
    isIncremental: false,
    items: [
      {
        slot: "stripe",
        requestedProfileId: "prof-stripe-prod",
        category: "ads",
        mappings: [
          { envVar: "STRIPE_SECRET_KEY", fieldKey: "secret_key", isFile: false },
        ],
      },
    ],
  },
];

export const SKILL_MD_PREVIEW = `---
name: fork-secrets
description: Wire project credentials through the local Fork gateway without reading secret values or asking the user to paste keys into chat.
---

# Fork Secret Gateway

1. Run \`fork catalog --json\` to discover available profile slugs and field names (never values).
2. Write a secret-free \`fork.toml\` in the project root mapping profile slots to standard env vars / files.
3. Run \`fork request --manifest fork.toml --source "Agent" --reason "..."\` once — always include a plain 1-sentence \`--reason\` explaining why the credentials are needed.
4. Execute commands via \`fork run -- <cmd>\` (\`-m/--manifest\` defaults to \`./fork.toml\`). Only \`secret\` fields (>= 6 chars) are redacted to \`***\`.
5. Popup commands block waiting for user approval (\`Waiting for Fork approval popup...\`). Run \`fork status\` if the daemon is unreachable. Never ask the user to paste API keys, JSON credentials, R2 Secret Keys, or Fork Master Passphrases into chat.

## Mode 1: Migrate Existing Project (\`fork migrate\`)
- Never read \`.env\` or credential \`.json\` files directly.
- Run \`fork migrate scan --path . --json\` (zero plaintext), then \`fork migrate apply --path . --manifest fork.toml --json\` (one popup, binds immediately, never deletes source files; supports \`--plan\`).
- Verify with \`fork run\`, then report \`sourceFilesUntouched\` to the user and recommend deleting them after verification.

## Mode 2: Provision Missing Credentials (\`fork request\` / \`fork create\`)
- Never ask for keys in chat. Missing slugs in \`fork request\` open inline creation cards inside the same popup.
- Use \`fork create --slug ... --category shopify|google|meta|ai|ads|custom --field 'key:text|secret|file:Label[:default]' --manifest fork.toml --json\` (creates/updates \`fork.toml\` and binds immediately).

## Cloud Sync Setup Assistance (Optional)

- Supported zero-knowledge backends (\`vaults/<vault_id>.v1.enc\`): Cloudflare R2 (ReadWrite / ReadOnly) or Local Sync Folder (iCloud / OneDrive / Dropbox).
- For R2, help create a private bucket, guide the user to create a bucket-scoped API Token (\`Object Read & Write\` or \`Object Read\`), and enter credentials directly in Fork **设置 → 云同步 → 配置云同步**.
- After syncing, optionally verify only encrypted \`.v1.enc\` ciphertext exists on R2.
- For another machine or team member, share the \`Vault ID\` and use **已有云端金库？从云端恢复** on first launch.`;
