import type { ProfileCategory, SecretField } from "@/types/fork";

export interface ProfileTemplate {
  key: string;
  label: string;
  category: ProfileCategory;
  name: string;
  slug: string;
  fields: SecretField[];
}

export const PROFILE_TEMPLATES: ProfileTemplate[] = [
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
    key: "meta-ads",
    label: "Meta Ads",
    category: "meta",
    name: "主站 Meta Ads",
    slug: "meta-ads-main",
    fields: [
      { key: "ad_account_id", label: "Ad Account ID (act_...)", kind: "text", value: "" },
      { key: "access_token", label: "System User Token", kind: "secret", value: "" },
      { key: "app_id", label: "App ID", kind: "text", value: "" },
      { key: "app_secret", label: "App Secret", kind: "secret", value: "" },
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

export function cloneTemplateFields(tpl: ProfileTemplate): SecretField[] {
  return tpl.fields.map((f) => ({ ...f }));
}
