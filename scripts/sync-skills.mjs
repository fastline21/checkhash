import { execSync } from "node:child_process";
import { cpSync, existsSync, mkdirSync, readdirSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const REPO = "https://github.com/faci-tech/agent-skills.git";
const tmp = join(tmpdir(), `faci-skills-${Date.now()}`);

try {
  execSync(`git clone --depth 1 ${REPO} "${tmp}"`, { stdio: "inherit" });

  const skillsSrc = join(tmp, "skills");
  const syncedSkills = [];
  if (existsSync(skillsSrc)) {
    mkdirSync(join(".agents", "skills"), { recursive: true });
    for (const entry of readdirSync(skillsSrc, { withFileTypes: true })) {
      if (!entry.isDirectory()) continue;
      const dest = join(".agents", "skills", entry.name);
      rmSync(dest, { recursive: true, force: true });
      cpSync(join(skillsSrc, entry.name), dest, { recursive: true });
      syncedSkills.push(entry.name);
    }
  }

  const rulesSrc = join(tmp, "rules");
  const syncedRules = [];
  if (existsSync(rulesSrc)) {
    mkdirSync(join(".agents", "rules"), { recursive: true });
    for (const entry of readdirSync(rulesSrc, { withFileTypes: true })) {
      if (!entry.isFile()) continue;
      cpSync(join(rulesSrc, entry.name), join(".agents", "rules", entry.name));
      syncedRules.push(entry.name);
    }
  }

  console.log(`Synced skills (${syncedSkills.length}): ${syncedSkills.join(", ") || "none"}`);
  console.log(`Synced rules (${syncedRules.length}): ${syncedRules.join(", ") || "none"}`);
} finally {
  rmSync(tmp, { recursive: true, force: true });
}
