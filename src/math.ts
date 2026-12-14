// remark-math only knows `$` and `$$`, and reads any two dollar signs as math.
// Models also write \( \) and \[ \], and people write prices.

// Fenced blocks and code spans are left exactly as written.
const CODE = /(^[ \t]*(`{3,}|~{3,})[\s\S]*?(?:^[ \t]*\2[`~]*[ \t]*$|(?![\s\S]))|(`+)(?:(?!\3)[\s\S])+?\3)/gm;

// In order: escaped dollar, display math, inline math, and a `$` that opens
// none. As in Pandoc, inline math has no space just inside its dollars and no
// digit right after the closing one, so "$5 and $10" stays text.
const DOLLARS = /(\\\$)|(\$\$[\s\S]+?\$\$)|(\$(?=[^\s$])(?:\\.|[^$\\\n])*?(?<=[^\s\\])\$(?!\d))|(\$)/g;

/** `$$ … $$` alone on its lines becomes a centred block. */
function block(body: string, indent: string) {
  return [`$$`, ...body.trim().split("\n").map((l) => l.trim()), `$$`].map((l) => indent + l).join("\n");
}

function prose(text: string) {
  return text
    .replace(/\\\[([\s\S]+?)\\\]/g, (_, body) => `$$${body}$$`)
    .replace(/\\\((.+?)\\\)/g, (_, body) => `$${body.trim()}$`)
    .replace(DOLLARS, (match, _escaped, _display, _inline, lone) => (lone ? "\\$" : match))
    .replace(/^([ \t]*)\$\$((?:(?!\$\$)[\s\S])+?)\$\$[ \t]*$/gm, (_, indent, body) => block(body, indent));
}

export function normalizeMath(text: string) {
  if (!text.includes("$") && !text.includes("\\(") && !text.includes("\\[")) return text;
  let out = "";
  let from = 0;
  for (const code of text.matchAll(CODE)) {
    out += prose(text.slice(from, code.index)) + code[0];
    from = code.index + code[0].length;
  }
  return out + prose(text.slice(from));
}
