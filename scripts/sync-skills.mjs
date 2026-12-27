import { execSync } from "node:child_process";
import { cpSync, mkdirSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const REPO = "https://github.com/faci-tech/agent-skills.git";
const SKILLS = ["pr-review", "pokemon-champion-ui"];
const RULES = ["desktop-ui.md"];

const tmp = join(tmpdir(), `faci-skills-${Date.now()}`);
execSync(`git clone --depth 1 ${REPO} "${tmp}"`, { stdio: "inherit" });

for (const skill of SKILLS) {
    const dest = join(".agents", "skills", skill);
    rmSync(dest, { recursive: true, force: true });
    mkdirSync(dest, { recursive: true });
    cpSync(join(tmp, "skills", skill), dest, { recursive: true });
}

mkdirSync(join(".agents", "rules"), { recursive: true });
for (const rule of RULES) {
    cpSync(join(tmp, "rules", rule), join(".agents", "rules", rule));
}

rmSync(tmp, { recursive: true, force: true });
console.log("Synced Faci-Tech skills into .agents/");