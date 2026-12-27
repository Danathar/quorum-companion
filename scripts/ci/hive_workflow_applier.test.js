// Pins the "Verify the approval" step of .github/workflows/hive-workflow-applier.yml to the copy
// hivecommons/hive tests. The step is the only authorization check between a repository_dispatch
// payload and a workflow diff marked ready for a maintainer to push. hivecommons/hive owns the
// test that runs it (hivecommons/hive#27131); this one only fails when the copy here is no longer
// that script. Run with `node --test scripts/ci/hive_workflow_applier.test.js` from the
// repository root; it needs only Node, no build.
"use strict";

const { test } = require("node:test");
const assert = require("node:assert");
const crypto = require("node:crypto");
const fs = require("node:fs");
const path = require("node:path");

const root = path.join(__dirname, "../..");
const workflow = fs.readFileSync(
  path.join(root, ".github/workflows/hive-workflow-applier.yml"),
  "utf8",
);

// Update this only after checking that the behaviour test in hivecommons/hive covers the new
// script.
const APPROVAL_STEP_SHA256 = "b43d02c4e05193a92aee2f9b69a89aa3c7c45d1189c4b189a80d511a624078d1";

const indentOf = (line) => line.match(/^ */)[0].length;

// The step's `run: |` script, cut on the block scalar's indentation and dedented, without
// trailing blank lines: the same extraction hivecommons/hive's behaviour test makes, so both
// hash the same bytes. A missing step or run block fails loudly instead of pinning nothing.
function approvalStepScript() {
  const lines = workflow.split("\n");
  const steps = lines.flatMap((line, i) =>
    line.trim() === "- name: Verify the approval" ? [i] : [],
  );
  assert.equal(steps.length, 1, 'the workflow must have exactly one "Verify the approval" step');
  const step = steps[0];
  const next = lines.findIndex(
    (line, i) => i > step && line.trim() !== "" && indentOf(line) <= indentOf(lines[step]),
  );
  const stepEnd = next === -1 ? lines.length : next;
  const run = lines.findIndex((line, i) => i > step && i < stepEnd && line.trim() === "run: |");
  assert.ok(run !== -1, 'the "Verify the approval" step no longer has a `run: |` script');
  const body = lines.slice(run + 1, stepEnd);
  const end = body.findIndex((line) => line.trim() !== "" && indentOf(line) <= indentOf(lines[run]));
  const block = end === -1 ? body : body.slice(0, end);
  const first = block.find((line) => line.trim() !== "");
  assert.ok(first !== undefined, 'the "Verify the approval" script is empty');
  return block
    .map((line) => (line.trim() === "" ? "" : line.slice(indentOf(first))))
    .join("\n")
    .replace(/\n+$/, "");
}

test('the applier\'s "Verify the approval" step is the copy hivecommons/hive tests', () => {
  const actual = crypto.createHash("sha256").update(approvalStepScript()).digest("hex");
  assert.equal(
    actual,
    APPROVAL_STEP_SHA256,
    'the "Verify the approval" script in .github/workflows/hive-workflow-applier.yml differs from ' +
      "the pinned copy. Nothing in this repository runs that script: make the change in " +
      "hivecommons/hive first, check that its behaviour test covers the new script, then copy the " +
      "step here and update APPROVAL_STEP_SHA256",
  );
});
