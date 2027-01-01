import type {
  ApprovalSelection,
  ProjectBinding,
} from "@/types/fork";

interface SlugLike {
  id: string;
  slug: string;
}

interface TomlSectionInput {
  projectName: string;
  bindings: {
    slot: string;
    profileSlug: string;
    mappings: { envVar: string; fieldKey: string; isFile: boolean }[];
  }[];
}

export function buildForkToml(input: TomlSectionInput): string {
  const lines: string[] = [];
  lines.push("[project]");
  lines.push(`name = "${input.projectName}"`);

  if (input.bindings.length > 0) {
    lines.push("");
    lines.push("[profiles]");
    for (const b of input.bindings) {
      lines.push(`${b.slot} = "${b.profileSlug}"`);
    }
  }

  const envLines: string[] = [];
  const fileLines: string[] = [];

  for (const b of input.bindings) {
    for (const m of b.mappings) {
      if (m.isFile) {
        fileLines.push(`${m.envVar} = "${b.slot}.${m.fieldKey}"`);
      } else {
        envLines.push(`${m.envVar} = "${b.slot}.${m.fieldKey}"`);
      }
    }
  }

  if (envLines.length > 0) {
    lines.push("");
    lines.push("[env]");
    lines.push(...envLines);
  }

  if (fileLines.length > 0) {
    lines.push("");
    lines.push("[files]");
    lines.push(...fileLines);
  }

  return lines.join("\n");
}

export function projectToForkToml(
  project: ProjectBinding,
  profiles: SlugLike[],
): string {
  const profileMap = new Map(profiles.map((p) => [p.id, p]));
  return buildForkToml({
    projectName: project.name,
    bindings: project.bindings.map((b) => ({
      slot: b.slot,
      profileSlug: profileMap.get(b.profileId)?.slug ?? b.slot,
      mappings: b.mappings,
    })),
  });
}

export function selectionToForkToml(
  projectName: string,
  selected: ApprovalSelection[],
  profiles: SlugLike[],
): string {
  const profileMap = new Map(profiles.map((p) => [p.id, p]));
  return buildForkToml({
    projectName,
    bindings: selected.map((s) => ({
      slot: s.slot,
      profileSlug:
        s.createdProfile?.slug ||
        profileMap.get(s.profileId)?.slug ||
        s.slot,
      mappings: s.mappings,
    })),
  });
}

export function projectToEnvPreview(
  project: ProjectBinding,
  profiles: { id: string; slug: string; fields: { key: string; kind: string; value: string; fileName?: string }[] }[],
): string {
  const profileMap = new Map(profiles.map((p) => [p.id, p]));
  const lines: string[] = [
    `# Exported temporarily by Fork (do NOT commit to Git)`,
    `# Project: ${project.name}`,
    "",
  ];
  for (const b of project.bindings) {
    const profile = profileMap.get(b.profileId);
    if (!profile) continue;
    lines.push(`# Profile: ${profile.slug}`);
    for (const m of b.mappings) {
      const field = profile.fields.find((f) => f.key === m.fieldKey);
      if (!field) continue;
      if (m.isFile) {
        lines.push(`${m.envVar}=./.fork-temp/${field.fileName ?? "credential.json"}`);
      } else {
        const displayVal =
          field.kind === "secret"
            ? `${field.value.slice(0, 4)}***${field.value.slice(-4)}`
            : field.value;
        lines.push(`${m.envVar}=${displayVal}`);
      }
    }
    lines.push("");
  }
  return lines.join("\n").trimEnd();
}
