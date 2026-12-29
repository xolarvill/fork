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
    description: "生产店铺管理与订单分析凭证（跨 SEO / 财务 / 广告复用）",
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
    description: "Staging 沙箱店铺，用于脚本联调与模板测试",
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
    description: "Google Analytics 4 Data API（含临时挂载服务账号 JSON）",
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
    description: "Search Console 关键词与收录数据只读权限",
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
    description: "通用文本生成与广告素材批量改写",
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
    description: "生产支付与结算接口（已开启高敏二次确认）",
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
    summary: "静默运行 python audit.py，拦截并打码 1 处意外输出的 SHOPIFY_TOKEN",
    redactionCount: 1,
  },
  {
    id: "act-2",
    timestamp: minsAgo(42),
    type: "silent_run",
    projectName: "seo-audit",
    profileSlugs: ["gsc-main", "ga4-main"],
    summary: "静默运行 python sync_search.py（动态挂载 2 个临时 JSON，退出后已销毁）",
  },
  {
    id: "act-3",
    timestamp: hoursAgo(2),
    type: "silent_run",
    projectName: "ads-creative",
    profileSlugs: ["shopify-main", "openai-main"],
    summary: "静默运行 pnpm generate:copy",
  },
  {
    id: "act-4",
    timestamp: daysAgo(3),
    type: "approval",
    projectName: "ads-creative",
    profileSlugs: ["shopify-main", "openai-main"],
    summary: "一次性批量批准并绑定 2 个凭证包（来源：Claude Code）",
  },
  {
    id: "act-5",
    timestamp: daysAgo(8),
    type: "approval",
    projectName: "seo-audit",
    profileSlugs: ["shopify-main", "gsc-main", "ga4-main"],
    summary: "一次性批量批准并绑定 3 个凭证包（来源：Codex）",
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
};

export const MOCK_SCENARIOS: MockScenario[] = [
  {
    key: "finance-batch",
    label: "财务项目 · 首次批量接入 (3 个凭证包)",
    description: "模拟 Agent 一次申请 Shopify + GA4 + GSC，含临时 JSON 挂载",
    projectName: "finance-report",
    projectPath: "D:\\CODING\\finance-report",
    sourceLabel: "Claude Code · 批量请求",
    isIncremental: false,
    items: [
      {
        slot: "shopify",
        requestedProfileId: "prof-shopify-main",
        category: "shopify",
        reason: "拉取订单与退款流水",
        mappings: [
          { envVar: "SHOPIFY_DOMAIN", fieldKey: "domain", isFile: false },
          { envVar: "SHOPIFY_ADMIN_TOKEN", fieldKey: "admin_token", isFile: false },
        ],
      },
      {
        slot: "ga4",
        requestedProfileId: "prof-ga4-main",
        category: "google",
        reason: "核算各渠道转化与 ROI",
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
        reason: "自然流量贡献归因",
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
    label: "SEO 项目 · 增量新增 (1 个凭证包)",
    description: "仅弹出新增的 OpenAI API 凭证，不动已有绑定",
    projectName: "seo-audit",
    projectPath: "D:\\CODING\\seo-audit",
    sourceLabel: "Codex · 增量请求",
    isIncremental: true,
    items: [
      {
        slot: "openai",
        requestedProfileId: "prof-openai-main",
        category: "ai",
        reason: "批量生成 meta description 建议",
        mappings: [
          { envVar: "OPENAI_API_KEY", fieldKey: "api_key", isFile: false },
        ],
      },
    ],
  },
  {
    key: "billing-sensitive",
    label: "账单对账 · 高敏凭证 (需生物识别)",
    description: "请求标星的高敏 Stripe Key，演示强制二次验证提示",
    projectName: "billing-sync",
    projectPath: "D:\\CODING\\billing-sync",
    sourceLabel: "Antigravity · 高敏请求",
    isIncremental: false,
    items: [
      {
        slot: "stripe",
        requestedProfileId: "prof-stripe-prod",
        category: "ads",
        reason: "核对生产结算单与手续费",
        mappings: [
          { envVar: "STRIPE_SECRET_KEY", fieldKey: "secret_key", isFile: false },
        ],
      },
    ],
  },
];

export const SKILL_MD_PREVIEW = `---
name: fork-secrets
description: Request and run project credentials through the local Fork gateway without reading secret values.
---

# Fork Skill (Zero-Exposure Workflow)

1. Run \`fork catalog --json\` to discover available profile slugs and field names (never values).
2. Write a secret-free \`fork.toml\` in the project root mapping profile slots to standard env vars / files.
3. Run \`fork request\` once — Fork merges all required profiles into a single user approval popup.
4. Execute commands via \`fork run -- <cmd>\`. Keep project source code completely unaware of Fork.
5. Never ask the user to paste API keys or JSON credentials into chat.`;
