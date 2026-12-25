import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { renderReleaseNotesHtml } from "../src/markdown.ts";

describe("renderReleaseNotesHtml", () => {
  it("escapes raw HTML before formatting markdown", () => {
    const html = renderReleaseNotesHtml(
      `## Release <script>alert(1)</script>\n\nHello <img src=x onerror="alert(1)"> **world**`
    );
    assert.equal(html.includes("<script>"), false);
    assert.equal(html.includes("<img"), false);
    assert.ok(html.includes("&lt;script&gt;alert(1)&lt;/script&gt;"));
    assert.ok(html.includes("<strong>world</strong>"));
  });

  it("renders headings, bold text, inline code, and unordered/ordered lists", () => {
    const md = [
      "## MacMoji v1.0.4",
      "",
      "**What's fixed**",
      "- `Alt+E` updates `Esc` cleanly",
      "- Keeps `:grinning_face:` shortcodes intact",
      "",
      "1. Run installer",
      "2. Press **Alt+E**",
    ].join("\n");

    const html = renderReleaseNotesHtml(md);
    assert.ok(html.includes('<h4 class="notes-heading">MacMoji v1.0.4</h4>'));
    assert.ok(html.includes('<p class="notes-para"><strong>What&#39;s fixed</strong></p>'));
    assert.ok(html.includes('<ul class="notes-list">'));
    assert.ok(html.includes('<code class="notes-code">Alt+E</code>'));
    assert.ok(html.includes('<code class="notes-code">:grinning_face:</code>'));
    assert.ok(html.includes('<ol class="notes-list"><li>Run installer</li><li>Press <strong>Alt+E</strong></li></ol>'));
  });

  it("keeps markdown syntax literal inside inline code spans", () => {
    const html = renderReleaseNotesHtml("Use `**not-bold**` and `[x](https://example.com)` safely.");
    assert.ok(html.includes('<code class="notes-code">**not-bold**</code>'));
    assert.ok(html.includes('<code class="notes-code">[x](https://example.com)</code>'));
    assert.equal(html.includes("<a "), false);
  });

  it("allows safe http/https links and strips unsafe schemes", () => {
    const html = renderReleaseNotesHtml(
      `Read [Notes](https://github.com/xAbdoAT/MacMoji/releases?a=1&b=2), [Bad](javascript:alert(1)), [Data](data:text/html,<script>), and https://example.com/docs.`
    );
    assert.ok(
      html.includes(
        '<a class="notes-link" href="https://github.com/xAbdoAT/MacMoji/releases?a=1&amp;b=2" target="_blank" rel="noopener noreferrer">Notes</a>'
      )
    );
    assert.ok(
      html.includes(
        '<a class="notes-link" href="https://example.com/docs" target="_blank" rel="noopener noreferrer">https://example.com/docs</a>.'
      )
    );
    assert.equal(html.includes("javascript:"), false);
    assert.equal(html.includes("data:text/html"), false);
  });
});
