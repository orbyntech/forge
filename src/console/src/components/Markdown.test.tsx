import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";

import { Markdown } from "./Markdown";

const html = (text: string) => renderToStaticMarkup(<Markdown text={text} />);

describe("Markdown", () => {
  it("never passes on HTML or script links", () => {
    const out = html("<img src=x onerror=alert(1)>\n\n[go](javascript:alert)\n\n| <b>a</b> | b |\n| --- | --- |\n| [x](data:text) | y |");
    expect(out).not.toMatch(/<img|<b>|javascript:|data:text/);
    expect(html("[go](https://example.com/a)")).toContain('href="https://example.com/a"');
  });

  it("renders tables, with literal bars and short rows", () => {
    const out = html("Before\n| File | For |\n| --- | :-: |\n| `a` | x \\| y |\n| only |\n\nAfter");
    expect(out.match(/<tr>/g)).toHaveLength(3);
    expect(out).toContain("x | y");
    expect(out).toMatch(/<p[^>]*>Before<\/p>/);
    expect(out).toMatch(/<p[^>]*>After<\/p>/);
  });

  it("does not take a paragraph with a bar for a table", () => {
    expect(html("a | b\nc | d")).not.toContain("<table");
  });

  it("joins the wrapped lines of a list item", () => {
    const out = html("- one\n  more\n- two");
    expect(out.match(/<li>/g)).toHaveLength(2);
    expect(out).toContain("one more");
  });

  it("always ends, also with odd line breaks and very long lines", () => {
    expect(html("# a\rb\u2028# c")).toContain("b");
    expect(html("#######\n# \n```")).toContain("#######");
    const started = performance.now();
    html(`a | b\n${" ".repeat(50_000)}x|\n\n${"[".repeat(50_000)}`);
    expect(performance.now() - started).toBeLessThan(1000);
  });

  it("names GitHub's callouts", () => {
    expect(html("> [!NOTE]\n> Read this")).toContain("<strong>Note:</strong> Read this");
  });
});
