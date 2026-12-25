const HTML_ESCAPES: Record<string, string> = {
  "&": "&amp;",
  "<": "&lt;",
  ">": "&gt;",
  '"': "&quot;",
  "'": "&#39;",
};

export function escapeHtml(raw: string): string {
  return raw.replace(/[&<>"']/g, (ch) => HTML_ESCAPES[ch] || ch);
}

function formatBold(escapedText: string): string {
  return escapedText.replace(/\*\*(\S(?:[^*]*?\S)?)\*\*/g, "<strong>$1</strong>");
}

function isSafeExternalUrl(escapedUrl: string): boolean {
  if (!/^https?:\/\/[^\s<>"']+$/i.test(escapedUrl)) return false;
  if (
    escapedUrl.includes("&lt;") ||
    escapedUrl.includes("&gt;") ||
    escapedUrl.includes("&quot;") ||
    escapedUrl.includes("&#39;") ||
    escapedUrl.includes("&#")
  ) {
    return false;
  }
  return true;
}

function formatTextAndBareUrls(escapedText: string): string {
  const parts = escapedText.split(/(https?:\/\/[^\s<>()]+)/g);
  return parts
    .map((part) => {
      if (/^https?:\/\//i.test(part)) {
        const stripped = part.replace(/[.,;:!?]+$/, "");
        const trailing = part.slice(stripped.length);
        if (isSafeExternalUrl(stripped)) {
          return (
            `<a class="notes-link" href="${stripped}" target="_blank" rel="noopener noreferrer">${stripped}</a>` +
            trailing
          );
        }
      }
      return formatBold(part);
    })
    .join("");
}

function formatNonCodeSegment(escapedText: string): string {
  const parts = escapedText.split(/(\[[^\]\n]+\]\([^)\n]*\))/g);
  return parts
    .map((part) => {
      const m = part.match(/^\[([^\]\n]+)\]\(([^)\n]*)\)$/);
      if (m) {
        const labelHtml = formatBold(m[1]);
        const url = m[2].trim();
        if (isSafeExternalUrl(url)) {
          return `<a class="notes-link" href="${url}" target="_blank" rel="noopener noreferrer">${labelHtml}</a>`;
        }
        return labelHtml;
      }
      return formatTextAndBareUrls(part);
    })
    .join("");
}

export function renderInlineMarkdown(raw: string): string {
  const escaped = escapeHtml(raw);
  const codeParts = escaped.split(/(`[^`\n]+`)/g);
  return codeParts
    .map((part) => {
      if (part.startsWith("`") && part.endsWith("`") && part.length >= 2) {
        return `<code class="notes-code">${part.slice(1, -1)}</code>`;
      }
      return formatNonCodeSegment(part);
    })
    .join("");
}

export function renderReleaseNotesHtml(markdown: string): string {
  const normalized = markdown.replace(/\r\n?/g, "\n").trim();
  if (!normalized) return "";

  const blocks: string[] = [];
  let paraLines: string[] = [];
  let listType: "ul" | "ol" | null = null;
  let listItems: string[] = [];

  const flushPara = () => {
    if (paraLines.length === 0) return;
    blocks.push(`<p class="notes-para">${renderInlineMarkdown(paraLines.join(" "))}</p>`);
    paraLines = [];
  };

  const flushList = () => {
    if (!listType || listItems.length === 0) {
      listType = null;
      listItems = [];
      return;
    }
    const itemsHtml = listItems.map((item) => `<li>${renderInlineMarkdown(item)}</li>`).join("");
    blocks.push(`<${listType} class="notes-list">${itemsHtml}</${listType}>`);
    listType = null;
    listItems = [];
  };

  for (const line of normalized.split("\n")) {
    const trimmed = line.trim();
    if (!trimmed) {
      flushPara();
      flushList();
      continue;
    }

    const heading = trimmed.match(/^(#{1,4})\s+(.+)$/);
    if (heading) {
      flushPara();
      flushList();
      const isMajor = heading[1].length <= 2;
      const tag = isMajor ? "h4" : "h5";
      const cls = isMajor ? "notes-heading" : "notes-heading notes-sub";
      blocks.push(`<${tag} class="${cls}">${renderInlineMarkdown(heading[2].trim())}</${tag}>`);
      continue;
    }

    if (/^[-*_]{3,}$/.test(trimmed)) {
      flushPara();
      flushList();
      blocks.push('<hr class="notes-divider" />');
      continue;
    }

    const ulMatch = line.match(/^\s*[-*•]\s+(.+)$/);
    if (ulMatch) {
      flushPara();
      if (listType !== "ul") flushList();
      listType = "ul";
      listItems.push(ulMatch[1].trim());
      continue;
    }

    const olMatch = line.match(/^\s*\d+[.)]\s+(.+)$/);
    if (olMatch) {
      flushPara();
      if (listType !== "ol") flushList();
      listType = "ol";
      listItems.push(olMatch[1].trim());
      continue;
    }

    if (listType) flushList();
    paraLines.push(trimmed);
  }

  flushPara();
  flushList();
  return blocks.join("");
}
