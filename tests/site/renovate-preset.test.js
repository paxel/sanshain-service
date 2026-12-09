// The Renovate preset (renovate/sanshain.json) reads the requires of every
// sanshain.yaml and asks the service for the GA versions of each Producer's
// line. Its JSONata, its file pattern and its URLs are checked here against
// what the service and the Producers page really offer.
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import jsonata from "jsonata";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
/**
 * @typedef {{
 *   customManagers: {
 *     fileFormat: string;
 *     managerFilePatterns: string[];
 *     matchStrings: string[];
 *     datasourceTemplate: string;
 *     versioningTemplate: string;
 *   }[];
 *   customDatasources: {
 *     sanshain: { defaultRegistryUrlTemplate: string; format: string; transformTemplates: string[] };
 *   };
 *   packageRules: { matchDatasources: string[]; prBodyNotes: string[] }[];
 * }} Preset
 */
const preset = /** @type {Preset} */ (
  JSON.parse(fs.readFileSync(path.join(root, "renovate/sanshain.json"), "utf8"))
);
const manager = preset.customManagers[0];
assert.ok(manager);
const datasource = preset.customDatasources.sanshain;
const rule = preset.packageRules[0];
assert.ok(rule);
const apiYaml = fs.readFileSync(path.join(root, "api.yaml"), "utf8");

/**
 * What JSONata answers, as plain JSON: its objects have no prototype.
 * @param {unknown} value
 * @returns {unknown}
 */
function plain(value) {
  return JSON.parse(JSON.stringify(value));
}

/** @param {string} pattern A Renovate regex pattern, `/…/`. */
function regex(pattern) {
  const match = /^\/(.*)\/([a-z]*)$/.exec(pattern);
  assert.ok(match, `not a regex pattern: ${pattern}`);
  return new RegExp(/** @type {string} */ (match[1]), match[2]);
}

void test("the preset reads every sanshain.yaml at any depth, and nothing else", () => {
  assert.equal(manager.fileFormat, "yaml");
  const patterns = manager.managerFilePatterns.map((pattern) => regex(pattern));
  /** @param {string} file */
  const read = (file) => patterns.some((p) => p.test(file));
  for (const file of ["sanshain.yaml", "modules/billing/sanshain.yaml"]) {
    assert.ok(read(file), file);
  }
  for (const file of ["sanshain.yml", "my-sanshain.yaml", "sanshain.yaml.bak"]) {
    assert.ok(!read(file), file);
  }
});

void test("every require becomes a dependency on its Producer's version line", async () => {
  const yaml = {
    serviceName: "shop",
    requires: [
      { serviceName: "orders", version: "1.0.0", endpoints: [{ method: "GET", path: "/v1" }] },
      { serviceName: "events", apiType: "asyncapi", version: "1.2.0", endpoints: [] },
      { serviceName: "broken", version: 1, endpoints: [] },
    ],
  };
  const query = jsonata(/** @type {string} */ (manager.matchStrings[0]));
  const deps = /** @type {unknown} */ (await query.evaluate(yaml));
  assert.deepEqual(plain(deps), [
    { depName: "orders", packageName: "orders/versions?api_type=openapi", currentValue: "1.0.0" },
    { depName: "events", packageName: "events/versions?api_type=asyncapi", currentValue: "1.2.0" },
  ]);
  assert.equal(manager.datasourceTemplate, "custom.sanshain");
  assert.equal(manager.versioningTemplate, "semver");
});

void test("only GA versions are offered, with the time they were provided", async () => {
  const answer = [
    {
      api_type: "openapi",
      version: "1.3.0",
      stability: "snapshot",
      created_at: "2026-12-04T10:00:00Z",
    },
    { api_type: "openapi", version: "1.2.0", stability: "ga", created_at: "2026-12-03T10:00:00Z" },
    { api_type: "openapi", version: "1.0.0", stability: "ga", created_at: "2026-11-01T10:00:00Z" },
  ];
  let data = /** @type {unknown} */ (answer);
  for (const transform of datasource.transformTemplates) {
    data = await jsonata(transform).evaluate(data);
  }
  assert.deepEqual(plain(data), {
    releases: [
      { version: "1.2.0", releaseTimestamp: "2026-12-03T10:00:00Z" },
      { version: "1.0.0", releaseTimestamp: "2026-11-01T10:00:00Z" },
    ],
  });
  const first = jsonata(/** @type {string} */ (datasource.transformTemplates[0]));
  const single = /** @type {unknown} */ (await first.evaluate([answer[1]]));
  assert.deepEqual(plain(single), {
    releases: [{ version: "1.2.0", releaseTimestamp: "2026-12-03T10:00:00Z" }],
  });
});

void test("the fields the transform reads are what the versions endpoint answers", () => {
  const start = apiYaml.indexOf("\n    ProducerVersionInfo:");
  assert.ok(start > 0);
  const schema = apiYaml.slice(start, start + 600);
  for (const field of ["version", "stability", "created_at"]) {
    assert.match(schema, new RegExp(`\\n {8}- ${field}\\n`), field);
  }
  assert.match(apiYaml, /\n {2}\/producers\/\{producername\}\/versions:\n/);
  assert.equal(datasource.format, "json");
  assert.equal(datasource.defaultRegistryUrlTemplate, "{{arg0}}/producers/{{{packageName}}}");
});

void test("the PR links the diff on the Producers page with the parameters it reads", () => {
  const note = rule.prBodyNotes[0];
  assert.ok(note);
  assert.deepEqual(rule.matchDatasources, ["custom.sanshain"]);
  assert.match(note, /\]\(\{\{arg0\}\}\/producers\.html\?/);
  assert.ok(fs.existsSync(path.join(root, "static/producers.html")));
  const page = fs.readFileSync(path.join(root, "static/js/pages/producers.js"), "utf8");
  for (const param of ["service", "api_type", "from", "to"]) {
    assert.ok(note.includes(`${param}=`), param);
    assert.ok(page.includes(`params.get("${param}")`), param);
  }
});
