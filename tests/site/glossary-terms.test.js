// Tests for the glossary hovers of the site build (san-1111): the first use of
// a glossary term in every h2 section links to its entry, with the entry's
// first sentence as the title.
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import {
  firstSentence,
  htmlTokens,
  markTerms,
  parseGlossary,
} from "../../scripts/site/glossary-terms.js";
import { GLOSSARY_URL, collectPages } from "../../scripts/build-site.js";

const REPO = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");

const GLOSSARY = `
<dl>
  <dt id="snapshot" data-terms="snapshot|snapshots">Snapshot</dt>
  <dd>A version that may still change. It expires.</dd>
  <dt id="dev-graph" data-terms="dev graph">Dev graph</dt>
  <dd>The default view: everything (info.version included) recorded. More.</dd>
  <dt id="graph-word" data-terms="graph">Graph</dt>
  <dd>Any <em>graph</em> &amp; its edges.</dd>
  <dt id="tag" data-terms="tag|!git tag">Tag</dt>
  <dd>The release name a build declares.</dd>
  <dt id="sanshain" data-terms="Sanshain">Sanshain</dt>
  <dd>The registry.</dd>
  <dt id="unmarked">Unmarked</dt>
  <dd>Never marked.</dd>
  <dt id="blocks-only" data-terms="!nothing">Blocks only</dt>
  <dd>Has no spelling.</dd>
</dl>`;

const TERMS = parseGlossary(GLOSSARY);
const HREF = "../start/glossary.html";

/**
 * The ids a body's marks point at, in order.
 * @param {string} html
 * @returns {string[]}
 */
function marked(html) {
  return [...html.matchAll(/<a class="term" href="[^"#]*#([^"]+)"/g)].map((m) => String(m[1]));
}

void test("firstSentence stops at a full stop followed by a capital, not inside a name", () => {
  assert.equal(
    firstSentence("A version that may still change. It expires."),
    "A version that may still change.",
  );
  assert.equal(
    firstSentence("Read from info.version here. Then more."),
    "Read from info.version here.",
  );
  assert.equal(firstSentence("No full stop at all"), "No full stop at all");
  assert.equal(firstSentence("Ends here."), "Ends here.");
});

void test("parseGlossary reads the spellings, the blocks and the first sentence as plain text", () => {
  assert.deepEqual(
    TERMS.map((t) => t.id),
    ["snapshot", "dev-graph", "graph-word", "tag", "sanshain"],
  );
  const graph = TERMS.find((t) => t.id === "graph-word");
  assert.equal(graph?.hover, "Any graph & its edges.");
  const tag = TERMS.find((t) => t.id === "tag");
  assert.ok(tag);
  assert.deepEqual(tag.spellings, ["tag"]);
  assert.deepEqual(tag.blocks, ["git tag"]);
  assert.equal(
    TERMS.find((t) => t.id === "dev-graph")?.hover,
    "The default view: everything (info.version included) recorded.",
  );
});

void test("markTerms links the first use in a section, with the hover as title", () => {
  const out = markTerms("<p>A snapshot and another snapshot.</p>", TERMS, HREF);
  assert.equal(
    out,
    '<p>A <a class="term" href="../start/glossary.html#snapshot" title="A version that may still change.">snapshot</a> and another snapshot.</p>',
  );
});

void test("every h2 starts a new section; h3 does not", () => {
  const body = "<p>snapshot</p><h3>Sub</h3><p>snapshot</p><h2>Next</h2><p>snapshots here</p>";
  assert.deepEqual(marked(markTerms(body, TERMS, HREF)), ["snapshot", "snapshot"]);
});

void test("headings, code, pre, links and data-no-term are never marked", () => {
  const body =
    "<h2>snapshot</h2><p><code>snapshot</code> <a href=x>snapshot</a></p>" +
    "<pre>snapshot</pre><p><span data-no-term>snapshot <b>tag</b></span></p>" +
    "<p>then snapshot and tag</p>";
  const out = markTerms(body, TERMS, HREF);
  assert.deepEqual(marked(out), ["snapshot", "tag"]);
  assert.match(
    out,
    /<p>then <a class="term"[^>]*>snapshot<\/a> and <a class="term"[^>]*>tag<\/a><\/p>$/,
  );
});

void test("the longest spelling at a place wins, and a word inside a longer word is left alone", () => {
  assert.deepEqual(marked(markTerms("<p>the dev graph and a graph</p>", TERMS, HREF)), [
    "dev-graph",
    "graph-word",
  ]);
  assert.deepEqual(
    marked(markTerms("<p>snapshotted, sanshain.yaml, Sanshain-branch</p>", TERMS, HREF)),
    [],
  );
  assert.deepEqual(marked(markTerms("<p>Ask Sanshain.</p>", TERMS, HREF)), ["sanshain"]);
});

void test("a block phrase keeps its words unmarked", () => {
  assert.deepEqual(marked(markTerms("<p>a git tag, then a tag</p>", TERMS, HREF)), ["tag"]);
  const out = markTerms("<p>a git tag, then a tag</p>", TERMS, HREF);
  assert.match(out, /^<p>a git tag, then a <a class="term"/);
});

void test("comments, void and self-closing elements do not start or end a skipped part", () => {
  const body = "<!-- snapshot --><p>x<br>y<img src=a.png/> snapshot</p>";
  assert.deepEqual(marked(markTerms(body, TERMS, HREF)), ["snapshot"]);
});

void test("a body without terms, or no terms at all, is left as it is", () => {
  assert.equal(markTerms("<p>plain</p>", TERMS, HREF), "<p>plain</p>");
  assert.equal(markTerms("<p>snapshot</p>", [], HREF), "<p>snapshot</p>");
});

void test("htmlTokens splits comments, tags and text and drops an unclosed tag start", () => {
  assert.deepEqual(htmlTokens('<!-- a > b --><p class="x">Hi</p>'), [
    "<!-- a > b -->",
    '<p class="x">',
    "Hi",
    "</p>",
  ]);
  assert.deepEqual(htmlTokens("<!-- open <b>x"), ["<!-- open <b>", "x"]);
  assert.deepEqual(htmlTokens("a < b"), ["a ", " b"]);
  assert.deepEqual(htmlTokens(""), []);
});

void test("parseGlossary leaves no tag start in a hover, even from a broken tag", () => {
  const source =
    '<dl><dt id="x" data-terms="x">X</dt><dd>A <scr<b>ipt>x &lt;b&gt; thing.</dd></dl>';
  const [term] = parseGlossary(source);
  assert.equal(term?.hover, "A ipt>x <b> thing.");
});

void test("the site's glossary gives every marked term a hover that ends a sentence", () => {
  const source = fs.readFileSync(path.join(REPO, "site", GLOSSARY_URL), "utf8");
  const terms = parseGlossary(source);
  assert.ok(terms.length >= 50, `only ${String(terms.length)} glossary terms carry spellings`);
  for (const term of terms) assert.match(term.hover, /[.!?]$/, term.id);
});

void test("the built pages mark terms and link the glossary; the glossary itself is not marked", () => {
  const pages = collectPages();
  const glossary = pages.find((p) => p.url === GLOSSARY_URL);
  assert.ok(glossary);
  assert.doesNotMatch(glossary.body, /class="term"/);
  const concepts = pages.find((p) => p.url === "start/concepts.html");
  assert.match(concepts?.body ?? "", /<a class="term" href="\.\.\/start\/glossary\.html#producer"/);
  const page = pages.find((p) => p.url === "developer/clients/go.html");
  assert.match(page?.body ?? "", /<a class="term" href="\.\.\/\.\.\/start\/glossary\.html#/);
});

void test("an authored glossary link counts as the first use and gets the hover as title", () => {
  const body =
    '<p><a href="glossary.html#snapshot">snapshot</a>, then snapshot</p>' +
    '<p><a href="glossary.html#tag" title="own">tag</a> <a href="other.html#tag">tag</a></p>' +
    '<p><a href="glossary.html#unknown-id">x</a></p>';
  const out = markTerms(body, TERMS, HREF);
  assert.deepEqual(marked(out), []);
  assert.match(
    out,
    /<a href="glossary\.html#snapshot" title="A version that may still change\.">snapshot<\/a>, then snapshot/,
  );
  assert.match(out, /<a href="glossary\.html#tag" title="own">tag<\/a>/);
  assert.match(out, /<a href="glossary\.html#unknown-id">x<\/a>/);
});
