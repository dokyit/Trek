import type { Invoice } from "./types";

export function invoicesToCsv(invoices: Invoice[]) {
  const lines = invoices.map((i) => [i.number, i.date, i.total].join(","));
  return ["Number,Date,Total", ...lines].join("\n");
}
