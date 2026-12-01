#!/usr/bin/env node
// Gate 2 in docs/upgrade-path.md. Run before any build whose hash could reach a vote.
//   node scripts/check-security-backports.mjs
// Fails if the pinned polkadot-sdk commit lacks a required fix, or if the release branch has
// moved past the pin in code this runtime compiles and nobody has written down a decision.
// Exit 0 clear, 2 gate failed, 1 could not check. Failing to check never counts as clear.
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";

const ROOT = new URL("..", import.meta.url).pathname;
const REPO = "paritytech/polkadot-sdk";
const pin = Object.fromEntries(
  [...readFileSync(`${ROOT}scripts/sdk-pin.sh`, "utf8").matchAll(/^(SDK_\w+)=(\S+)$/gm)].map((m) => [m[1], m[2]]),
);
const book = JSON.parse(readFileSync(`${ROOT}docs/security-backports.json`, "utf8"));

// Upstream paths for the crates runtime-minimal/Cargo.toml turns on, plus what they all stand on.
// Review 2026-11-29: Democracy was missing and three OpenGov-era paths were still listed.
const COMPILED = [
  "polkadot/xcm/",
  "polkadot/parachain/",
  "polkadot/runtime/common/",
  "cumulus/pallets/aura-ext/",
  "cumulus/pallets/collator-selection/",
  "cumulus/pallets/parachain-system/",
  "cumulus/pallets/session-benchmarking/",
  "cumulus/pallets/xcm/",
  "cumulus/pallets/xcmp-queue/",
  "cumulus/parachains/common/",
  "cumulus/parachains/pallets/parachain-info/",
  "cumulus/primitives/",
  "substrate/frame/aura/",
  "substrate/frame/authorship/",
  "substrate/frame/balances/",
  "substrate/frame/democracy/",
  "substrate/frame/executive/",
  "substrate/frame/identity/",
  "substrate/frame/message-queue/",
  "substrate/frame/multisig/",
  "substrate/frame/preimage/",
  "substrate/frame/proxy/",
  "substrate/frame/scheduler/",
  "substrate/frame/session/",
  "substrate/frame/support/",
  "substrate/frame/system/",
  "substrate/frame/timestamp/",
  "substrate/frame/transaction-payment/",
  "substrate/frame/treasury/",
  "substrate/frame/utility/",
  "substrate/primitives/",
];

// Every pallet the runtime turns on must be watched: a crate added to Cargo.toml without a
// path here would make the gate blind to it, so that stops the check.
{
  const toml = readFileSync(`${ROOT}runtime-minimal/Cargo.toml`, "utf8");
  const unwatched = [...toml.matchAll(/^\s*"pallet-([a-z-]+)",$/gm)]
    .map((m) => m[1].replace(/-rpc-runtime-api$/, ""))
    .filter((name) => !COMPILED.some((p) => p.endsWith(`/${name}/`)));
  if (unwatched.length) {
    console.log(`FAIL pallets compiled but not watched: ${unwatched.join(", ")}`);
    process.exit(2);
  }
}

const gh = (path, ...args) =>
  JSON.parse(execFileSync("gh", ["api", ...args, `repos/${REPO}/${path}`], { encoding: "utf8", maxBuffer: 1 << 28 }));

const failures = [];
try {
  for (const fix of book.required) {
    const c = gh(`compare/${fix.commit}...${pin.SDK_COMMIT}`);
    const inPin = c.status === "identical" || c.status === "ahead";
    console.log(`${inPin ? "ok  " : "FAIL"} #${fix.pr} (${fix.commit.slice(0, 10)}) ${inPin ? "is in the pin" : "is NOT in the pin"}`);
    if (!inPin) failures.push(`required fix #${fix.pr} is missing`);
  }

  const ahead = gh(`compare/${pin.SDK_COMMIT}...${pin.SDK_BRANCH}`);
  const reviewed = new Set(book.reviewed.map((r) => r.commit));
  console.log(`${pin.SDK_BRANCH} is ${ahead.ahead_by} commits past the pin`);
  for (const { sha, commit } of ahead.commits) {
    const files = gh(`commits/${sha}`).files.map((f) => f.filename);
    const touches = files.filter((f) => COMPILED.some((p) => f.startsWith(p)) && !/\/(tests?|benchmarks?|mock)(\/|\.rs$)/.test(f));
    if (!touches.length) continue;
    const title = commit.message.split("\n")[0];
    const known = reviewed.has(sha);
    console.log(`${known ? "seen" : "FAIL"} ${sha.slice(0, 10)} ${title}`);
    if (!known) {
      for (const f of touches.slice(0, 6)) console.log(`       ${f}`);
      failures.push(`${sha.slice(0, 10)} touches compiled code and has no decision in docs/security-backports.json`);
    }
  }
} catch (error) {
  console.error(`could not check: ${error.message}`);
  process.exit(1);
}

if (failures.length) {
  console.error(`\nGATE FAILED\n- ${failures.join("\n- ")}`);
  process.exit(2);
}
console.log("\ngate clear");
