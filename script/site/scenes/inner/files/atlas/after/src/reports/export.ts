import type { Report } from "./types";

export function toCsv({ columns, rows }: Report) {
  const lines = rows.map((r) => columns.map((c) => r[c]).join(","));
  return [columns.join(","), ...lines].join("\n");
}

export function downloadCsv(report: Report) {
  const file = new Blob([toCsv(report)], { type: "text/csv" });
  const link = document.createElement("a");
  link.href = URL.createObjectURL(file);
  link.download = "report.csv";
  link.click();
}
