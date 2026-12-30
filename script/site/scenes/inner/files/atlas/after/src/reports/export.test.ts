import { expect, test } from "vitest";
import { toCsv } from "./export";

test("keeps the order of the columns", () => {
  const report = { columns: ["day", "total"], rows: [{ total: 40, day: "Mon" }] };
  expect(toCsv(report)).toBe("day,total\nMon,40");
});
