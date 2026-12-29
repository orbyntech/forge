import { describe, expect, it } from "vitest";

import { addCondition, asPhrase, equals, layout, searchError, tokenize, writeName } from "./logQuery";
import { accept, type PropertyFacet, suggest } from "./logSuggest";

const kinds = (s: string) => tokenize(s).map((t) => `${t.kind}:${t.text}`);

describe("tokenize", () => {
  it("tells names, operators, values and keywords apart", () => {
    expect(kinds("Customer = 'acme' AND (Status >= 500 OR NOT Retry = true)")).toEqual([
      "name:Customer", "op:=", "string:acme", "keyword:AND", "bracket:(", "name:Status", "op:>=", "number:500", "keyword:OR", "keyword:NOT", "name:Retry", "op:=", "constant:true", "bracket:)",
    ]);
    expect(kinds("@Level IN ('Error', 'Fatal')")).toEqual(["builtin:@Level", "keyword:IN", "bracket:(", "string:Error", "comma:,", "string:Fatal", "bracket:)"]);
    expect(kinds('"my name" NOT LIKE \'x%\'')).toEqual(["name:my name", "keyword:NOT", "keyword:LIKE", "string:x%"]);
  });

  it("keeps plain text plain", () => {
    expect(kinds("timeout and retry")).toEqual(["text:timeout", "text:and", "text:retry"]);
    expect(kinds("failed in (db)")).toContain("text:in");
    expect(kinds("a = 1 and b = 2")).toContain("keyword:and");
    expect(kinds("Path=/a?b=c,d x")).toEqual(["name:Path", "op:=", "text:/a?b=c,d", "text:x"]);
    expect(tokenize("Name = 'ope").at(-1)).toMatchObject({ kind: "string", open: true });
  });
});

describe("conditions from a button", () => {
  it("quotes what needs quotes", () => {
    expect(equals("Customer", "it's")).toBe("Customer = 'it''s'");
    expect(equals("Status", 503)).toBe("Status = 503");
    expect(equals("my name", "x")).toBe('"my name" = \'x\'');
    expect(equals("Cached", null)).toBe("Cached IS NULL");
    expect(writeName("In")).toBe('"In"');
    expect(asPhrase("status=500 it's")).toBe("'status=500 it''s'");
  });

  it("adds brackets only around a loose OR, and never the same condition twice", () => {
    expect(addCondition("", "a = 1")).toBe("a = 1");
    expect(addCondition("a = 1", "b = 2")).toBe("a = 1 AND b = 2");
    expect(addCondition("a = 1 OR b = 2", "c = 3")).toBe("(a = 1 OR b = 2) AND c = 3");
    expect(addCondition("(a = 1 OR b = 2)", "c = 3")).toBe("(a = 1 OR b = 2) AND c = 3");
    expect(addCondition("a = 1 AND b = 2", "b = 2")).toBe("a = 1 AND b = 2");
  });
});

describe("layout", () => {
  it("puts each condition on its line and keeps lists, BETWEEN and strings whole", () => {
    expect(layout("Status IN (500, 503) AND (Customer = 'a OR b' OR NOT (Ms > 5 AND Ms < 9)) AND Ms BETWEEN 1 AND 2")).toBe(
      ["Status IN (500, 503)", "AND (", "  Customer = 'a OR b'", "  OR NOT (", "    Ms > 5", "    AND Ms < 9", "  )", ")", "AND Ms BETWEEN 1 AND 2"].join("\n"),
    );
    expect(layout("NOT (a = 1) timeout")).toBe("NOT (a = 1) timeout");
  });

  it("does not change what a search says", () => {
    const flat = (s: string) => tokenize(s).map((t) => t.text).join("|");
    for (const s of ["a = 1 OR (b = 2 AND c LIKE '%x%') d", "((a = 1 AND b = 2))", "a = 1)", "(a = 1 OR"]) expect(flat(layout(s))).toBe(flat(s));
  });
});

describe("suggest", () => {
  const facets: PropertyFacet[] = [
    { name: "Customer", kind: "text", count: 40, values: [{ value: "Acme GmbH", count: 30 }, { value: "it's", count: 10 }] },
    { name: "Status", kind: "number", count: 12, values: [{ value: "503", count: 12 }] },
    { name: "my name", kind: "text", count: 1, values: [] },
  ];
  const builtins = { level: ["Warning", "Error"], service: ["api"] };
  const labels = (s: string, caret = s.length) => suggest(s, caret, facets, builtins)?.items.map((i) => i.label);

  it("offers names first, then operators, then values, then AND and OR", () => {
    expect(labels("")?.slice(0, 3)).toEqual(["Customer", "Status", "my name"]);
    expect(labels("cus")).toEqual(["Customer"]);
    expect(labels("@Le")).toEqual(["@Level"]);
    expect(labels("Customer ")?.slice(0, 3)).toEqual(["=", "!=", "CONTAINS"]);
    expect(labels("Status ")?.slice(0, 4)).toEqual(["=", "!=", ">", ">="]);
    expect(labels("Customer = ")).toEqual(["Acme GmbH", "it's"]);
    expect(labels("Customer = 'ac")).toEqual(["Acme GmbH"]);
    expect(labels("@Level >= ")).toEqual(["Warning", "Error"]);
    expect(labels("@Level IN ('Error', ")).toEqual(["Warning", "Error"]);
    expect(labels("Status = 503 ")).toEqual(["AND", "OR"]);
    expect(labels("Status = 503 AND (")).toContain("Customer");
    expect(labels("Customer = 'Acme GmbH'")).toBeUndefined();
  });

  it("inserts what the language can read", () => {
    const choose = (text: string, label: string) => {
      const s = suggest(text, text.length, facets, builtins)!;
      return accept(text, s, s.items.find((i) => i.label === label)!);
    };
    expect(choose("NOT my", "my name").text).toBe('NOT "my name" ');
    expect(choose("Customer = 'it", "it's")).toEqual({ text: "Customer = 'it''s' ", caret: 19 });
    expect(choose("Status = 5", "503").text).toBe("Status = 503 ");
    expect(choose("@Level IN (", "Error").text).toBe("@Level IN ('Error'");
  });
});

it("reads the place of a mistake from the server's message", () => {
  expect(searchError("expected a value after this operator (character 9)")).toEqual({ text: "expected a value after this operator", at: 8 });
  expect(searchError("analytics is unavailable")).toBeUndefined();
});
