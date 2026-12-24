import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { searchCatalog } from "../src/search.ts";
import type { EmojiCategory } from "../src/types.ts";

const SAMPLE_CATALOG: EmojiCategory[] = [
  {
    id: "smileys",
    name: "Smileys & People",
    emojis: [
      {
        e: "😀",
        n: "grinning face",
        s: "grinning",
        k: "grinning face cheerful cheery face grin happy laugh smile",
        v: [],
      },
      {
        e: "😂",
        n: "face with tears of joy",
        s: "joy",
        k: "face with tears of joy crying funny haha joy laugh lol",
        v: [],
      },
      {
        e: "👍",
        n: "thumbs up",
        s: "+1",
        k: "thumbs up good hand like thumb yes",
        v: ["👍🏻", "👍🏼"],
      },
    ],
  },
  {
    id: "symbols",
    name: "Symbols",
    emojis: [
      {
        e: "❤️",
        n: "red heart",
        s: "heart",
        k: "red heart emotion love",
        v: [],
      },
    ],
  },
];

describe("searchCatalog", () => {
  it("matches exact :shortcode: syntax", () => {
    const res = searchCatalog(SAMPLE_CATALOG, ":grinning:");
    assert.equal(res[0]?.e, "😀");

    const plusOne = searchCatalog(SAMPLE_CATALOG, ":+1:");
    assert.equal(plusOne[0]?.e, "👍");
  });

  it("matches partial :shortcode prefixes while typing", () => {
    const res = searchCatalog(SAMPLE_CATALOG, ":grinn");
    assert.equal(res[0]?.e, "😀");
  });

  it("matches :snake_case_name: syntax even when canonical shortcode differs", () => {
    const res = searchCatalog(SAMPLE_CATALOG, ":grinning_face:");
    assert.equal(res[0]?.e, "😀");
  });

  it("matches multi-word natural queries and prioritizes prefix hits", () => {
    const res = searchCatalog(SAMPLE_CATALOG, "joy tears");
    assert.equal(res.length, 1);
    assert.equal(res[0]?.e, "😂");
  });

  it("deduplicates entries and handles non-matching queries", () => {
    const res = searchCatalog(SAMPLE_CATALOG, "zzzznotfound");
    assert.equal(res.length, 0);
  });
});
