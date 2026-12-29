// Glossary hovers (san-1111): the build marks the first use of each glossary
// term in every h2 section of a page with a link to its entry, whose title is
// the entry's first sentence. A reader who lands mid-page, and an agent that
// reads the HTML, gets the term explained where it stands; a reader who knows
// it reads on.
//
// The glossary decides what is marked: each `<dt id="…" data-terms="…">` lists
// the spellings of its term, separated by `|`, matched case-sensitively as
// whole words. A spelling that starts with `!` is a phrase that blocks a match
// inside it ("!git tag" keeps the `tag` of a git tag unmarked). An entry
// without `data-terms` is never marked. A page switches a word off with an
// element that carries `data-no-term`.

import { escapeHtml } from "./html.js";

/**
 * @typedef {{ id: string, hover: string, spellings: string[], blocks: string[] }} GlossaryTerm
 */

/** Elements whose text is never marked: headings, code, links and the like. */
const SKIP = new Set([
  "a",
  "abbr",
  "button",
  "code",
  "h1",
  "h2",
  "h3",
  "h4",
  "h5",
  "h6",
  "kbd",
  "pre",
  "samp",
  "script",
  "style",
  "summary",
  "svg",
  "title",
  "var",
]);

/** Elements that have no closing tag. */
const VOID = new Set([
  "area",
  "base",
  "br",
  "col",
  "embed",
  "hr",
  "img",
  "input",
  "link",
  "meta",
  "source",
  "track",
  "wbr",
]);

const NAMED = /** @type {Record<string, string>} */ ({
  amp: "&",
  lt: "<",
  gt: ">",
  quot: '"',
  apos: "'",
  nbsp: " ",
});

/**
 * @param {string} html
 * @returns {string}
 */
function plainText(html) {
  return withoutTags(html)
    .replace(/&(#x[0-9a-f]+|#\d+|[a-z]+);/gi, (whole, /** @type {string} */ ref) => {
      if (ref.startsWith("#")) {
        const code =
          ref[1] === "x" || ref[1] === "X"
            ? Number.parseInt(ref.slice(2), 16)
            : Number(ref.slice(1));
        return Number.isFinite(code) ? String.fromCodePoint(code) : whole;
      }
      return NAMED[ref.toLowerCase()] ?? whole;
    })
    .replace(/\s+/g, " ")
    .trim();
}

/**
 * Splits HTML into comments, tags and text, in order. A comment runs to its
 * `-->`, a tag to its `>`; a `<` that no `>` closes is the start of a broken
 * tag, never text (text writes it as `&lt;`), and is dropped. A scan, not a
 * regular expression, so a long broken comment costs no backtracking.
 * @param {string} html
 * @returns {string[]}
 */
export function htmlTokens(html) {
  /** @type {string[]} */
  const tokens = [];
  let i = 0;
  while (i < html.length) {
    if (html[i] !== "<") {
      const next = html.indexOf("<", i);
      const end = next === -1 ? html.length : next;
      tokens.push(html.slice(i, end));
      i = end;
      continue;
    }
    const commentEnd = html.startsWith("<!--", i) ? html.indexOf("-->", i + 4) : -1;
    if (commentEnd !== -1) {
      tokens.push(html.slice(i, commentEnd + 3));
      i = commentEnd + 3;
      continue;
    }
    const close = html.indexOf(">", i);
    if (close === -1) {
      i += 1;
      continue;
    }
    tokens.push(html.slice(i, close + 1));
    i = close + 1;
  }
  return tokens;
}

/**
 * @param {string} html
 * @returns {string}
 */
function withoutTags(html) {
  return htmlTokens(html)
    .filter((t) => !t.startsWith("<"))
    .join("");
}

/**
 * The first sentence of a glossary entry: up to the first `.`, `!` or `?`
 * that ends the text or is followed by a space and a capital letter or an
 * opening bracket, so "info.version" or "e.g. a" do not end it.
 * @param {string} text
 * @returns {string}
 */
export function firstSentence(text) {
  const m = /^.*?[.!?](?=\s+[A-Z(]|$)/.exec(text);
  return m ? m[0] : text;
}

/**
 * Reads the glossary page: every `<dt id data-terms>` followed by its `<dd>`.
 * @param {string} html the glossary page's source
 * @returns {GlossaryTerm[]}
 */
export function parseGlossary(html) {
  /** @type {GlossaryTerm[]} */
  const terms = [];
  const re = /<dt\s([^>]*)>[\s\S]*?<\/dt>\s*<dd(?:\s[^>]*)?>([\s\S]*?)<\/dd>/g;
  let m;
  while ((m = re.exec(html)) !== null) {
    const attrs = /** @type {string} */ (m[1]);
    const id = /\sid="([^"]+)"|^id="([^"]+)"/.exec(` ${attrs}`);
    const list = /\sdata-terms="([^"]*)"/.exec(` ${attrs}`);
    if (!id || !list) continue;
    const parts = /** @type {string} */ (list[1])
      .split("|")
      .map((s) => s.trim())
      .filter(Boolean);
    const spellings = parts.filter((s) => !s.startsWith("!"));
    if (spellings.length === 0) continue;
    terms.push({
      id: /** @type {string} */ (id[1] ?? id[2]),
      hover: firstSentence(plainText(/** @type {string} */ (m[2]))),
      spellings,
      blocks: parts.filter((s) => s.startsWith("!")).map((s) => s.slice(1)),
    });
  }
  return terms;
}

/** A letter, digit or one of `_ - . / @ $` touching a spelling makes it part of a longer word. */
const WORD_BEFORE = /[\p{L}\p{N}_\-./@$]/u;
const WORD_AFTER = /[\p{L}\p{N}_-]/u;

/**
 * Every whole-word position of `word` in `text`.
 * @param {string} text
 * @param {string} word
 * @returns {number[]}
 */
function wordPositions(text, word) {
  /** @type {number[]} */
  const found = [];
  let at = text.indexOf(word);
  while (at !== -1) {
    const before = at > 0 ? text.charAt(at - 1) : "";
    const end = at + word.length;
    const after = text.charAt(end);
    // "sanshain.yaml" is a file name, not the word "sanshain"; a sentence's full stop is fine.
    const dotted = (after === "." || after === "/") && WORD_AFTER.test(text.charAt(end + 1));
    if (!WORD_BEFORE.test(before) && !WORD_AFTER.test(after) && !dotted) found.push(at);
    at = text.indexOf(word, at + 1);
  }
  return found;
}

/**
 * Marks the terms in one text node. `used` holds the ids already marked in
 * this section and grows with every mark.
 * @param {string} text
 * @param {GlossaryTerm[]} terms
 * @param {Set<string>} used
 * @param {string} href the glossary page, relative to the page being built
 * @returns {string}
 */
function markText(text, terms, used, href) {
  /** @type {{ start: number, end: number, term: GlossaryTerm }[]} */
  const candidates = [];
  for (const term of terms) {
    if (used.has(term.id)) continue;
    /** @type {[number, number][]} */
    const blocked = [];
    for (const phrase of term.blocks) {
      for (const at of wordPositions(text, phrase)) blocked.push([at, at + phrase.length]);
    }
    for (const spelling of term.spellings) {
      for (const at of wordPositions(text, spelling)) {
        const end = at + spelling.length;
        if (blocked.some(([s, e]) => at < e && end > s)) continue;
        candidates.push({ start: at, end, term });
      }
    }
  }
  // Earliest first; at the same place the longest spelling wins ("dev graph" over "graph").
  candidates.sort((a, b) => a.start - b.start || b.end - a.end);
  let out = "";
  let cursor = 0;
  for (const c of candidates) {
    if (c.start < cursor || used.has(c.term.id)) continue;
    used.add(c.term.id);
    out +=
      text.slice(cursor, c.start) +
      `<a class="term" href="${href}#${c.term.id}" title="${escapeHtml(c.term.hover)}">` +
      `${text.slice(c.start, c.end)}</a>`;
    cursor = c.end;
  }
  return out + text.slice(cursor);
}

/**
 * A link the author wrote to a glossary entry counts as the term's first use in
 * its section, and gets the entry's first sentence as its title unless it has one.
 * @param {string} token an opening `<a …>` tag
 * @param {Map<string, GlossaryTerm>} byId
 * @param {Set<string>} used
 * @returns {string}
 */
function authoredLink(token, byId, used) {
  const target = /\shref="[^"#]*glossary\.html#([^"]+)"/.exec(token);
  const term = target ? byId.get(/** @type {string} */ (target[1])) : undefined;
  if (!term) return token;
  used.add(term.id);
  if (/\stitle=/.test(token)) return token;
  return token.replace(/>$/, ` title="${escapeHtml(term.hover)}">`);
}

/**
 * Marks the first use of each glossary term in every h2 section of a page
 * body (the part before the first h2 counts as a section of its own).
 * @param {string} body the page's HTML fragment
 * @param {GlossaryTerm[]} terms
 * @param {string} href the glossary page, relative to the page being built
 * @returns {string}
 */
export function markTerms(body, terms, href) {
  if (terms.length === 0) return body;
  /** @type {Set<string>} */
  let used = new Set();
  const byId = new Map(terms.map((t) => [t.id, t]));
  /** @type {string[]} */
  const skipping = [];
  let out = "";
  for (const token of htmlTokens(body)) {
    if (!token.startsWith("<")) {
      out += skipping.length > 0 ? token : markText(token, terms, used, href);
      continue;
    }
    const tag = token.startsWith("<!--") ? null : /^<\/?([a-zA-Z][\w-]*)/.exec(token);
    if (!tag) {
      out += token;
      continue;
    }
    const name = /** @type {string} */ (tag[1]).toLowerCase();
    out += name === "a" && !token.startsWith("</") ? authoredLink(token, byId, used) : token;
    if (token.startsWith("</")) {
      if (skipping.length > 0 && skipping[skipping.length - 1] === name) skipping.pop();
      continue;
    }
    if (name === "h2") used = new Set();
    if (VOID.has(name) || token.endsWith("/>")) continue;
    if (skipping.length > 0 || SKIP.has(name) || /\sdata-no-term[\s=>]/.test(token)) {
      skipping.push(name);
    }
  }
  return out;
}
