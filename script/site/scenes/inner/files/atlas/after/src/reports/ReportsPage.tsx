import { downloadCsv } from "./export";
import { Filters } from "./Filters";
import { ReportTable } from "./ReportTable";
import { useReport } from "./useReport";

export function ReportsPage() {
  const report = useReport();
  return (
    <main>
      <Filters report={report} />
      <button onClick={() => downloadCsv(report)}>
        Export CSV
      </button>
      <ReportTable rows={report.rows} />
    </main>
  );
}
