import { useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { CheckCircle2, FileJson, Images, TriangleAlert } from "lucide-react";
import { Button } from "@/components/ui/Button";
import { Modal } from "@/components/ui/Modal";
import { TextField } from "@/components/ui/TextField";
import { toast } from "@/components/ui/Toaster";
import { api } from "@/lib/api/commands";
import { errorMessage } from "@/lib/api/errors";
import type { CoverImportReport } from "@/lib/api/types";
import { useSync } from "@/stores/syncStore";

const EXAMPLE = `{
  "Pokemon - Emerald Version": "https://site.com/emerald.png",
  "Zelda - The Minish Cap": "capas/zelda.jpg"
}`;

/** Importa capas de um JSON (URL ou arquivo) e aplica aos saves que combinam pelo nome. */
export function ImportCoversDialog({
  open: isOpen,
  sourceId,
  onClose,
}: {
  open: boolean;
  sourceId: string;
  onClose: () => void;
}) {
  const [location, setLocation] = useState("");
  const [importing, setImporting] = useState(false);
  const [report, setReport] = useState<CoverImportReport | null>(null);
  const [error, setError] = useState<string | null>(null);

  const close = () => {
    if (importing) return;
    setReport(null);
    setError(null);
    onClose();
  };

  const browse = async () => {
    const file = await open({ multiple: false, title: "JSON de capas", filters: [{ name: "JSON", extensions: ["json"] }] });
    if (typeof file === "string") {
      setLocation(file);
      setError(null);
    }
  };

  const run = async () => {
    setImporting(true);
    setError(null);
    setReport(null);
    try {
      const result = await api.importCovers(sourceId, location);
      setReport(result);
      await useSync.getState().loadLibrary();
      if (result.applied.length > 0) toast.success("Capas importadas", `${result.applied.length} capa(s) aplicadas.`);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setImporting(false);
    }
  };

  return (
    <Modal
      open={isOpen}
      icon={<Images className="size-5" />}
      title="Importar capas de um JSON"
      description="O app lê o JSON, procura os jogos pelo nome e baixa só as capas dos saves que você tem."
      busy={importing}
      onClose={close}
      footer={
        <>
          <Button variant="ghost" onClick={close} disabled={importing}>
            {report ? "Fechar" : "Cancelar"}
          </Button>
          <Button variant="primary" loading={importing} disabled={!location.trim()} onClick={run}>
            {importing ? "Importando…" : "Importar"}
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-4">
        <div className="flex items-end gap-2">
          <TextField
            className="flex-1"
            label="URL ou arquivo do JSON"
            placeholder="https://… ou /caminho/capas.json"
            mono
            value={location}
            disabled={importing}
            onValueChange={(v) => {
              setLocation(v);
              setError(null);
            }}
            onKeyDown={(e) => e.key === "Enter" && location.trim() && !importing && void run()}
            error={error}
          />
          <Button
            className="mb-[22px]"
            icon={<FileJson className="size-4" />}
            onClick={browse}
            disabled={importing}
          >
            Arquivo
          </Button>
        </div>

        {report && <Report report={report} />}

        <details className="rounded-lg border border-line bg-surface px-3 py-2 text-xs text-muted">
          <summary className="cursor-pointer font-medium text-fg">Formato do JSON</summary>
          <p className="mt-2">
            Nome do jogo → endereço da imagem (PNG, JPEG, WebP ou GIF, até 8 MB). Também vale uma lista de{" "}
            <code className="font-mono text-fg">{`{ "title", "cover" }`}</code>. Caminhos relativos contam a partir do
            próprio JSON.
          </p>
          <pre className="mt-2 overflow-x-auto rounded-md bg-bg/60 p-2.5 font-mono text-[11px] text-fg">{EXAMPLE}</pre>
          <p className="mt-2">
            O nome não precisa ser idêntico: região e revisão entre parênteses são ignoradas. Se dois saves servirem
            para o mesmo nome, nenhum recebe a capa (use a capa individual no cartão do jogo).
          </p>
        </details>
      </div>
    </Modal>
  );
}

function Report({ report }: { report: CoverImportReport }) {
  const ok = report.applied.length > 0;
  return (
    <div className="flex flex-col gap-2 rounded-lg border border-line bg-surface px-3.5 py-3 text-xs">
      <div className="flex items-center gap-2 text-[13px] font-medium text-fg">
        {ok ? <CheckCircle2 className="size-4 text-success" /> : <TriangleAlert className="size-4 text-warning" />}
        {ok ? `${report.applied.length} de ${report.entries} capas aplicadas` : "Nenhuma capa aplicada"}
      </div>
      {report.applied.length > 0 && <p className="text-muted">{report.applied.join(" · ")}</p>}
      {report.unmatched > 0 && (
        <p className="text-subtle">
          {report.unmatched} {report.unmatched === 1 ? "entrada do JSON não corresponde" : "entradas do JSON não correspondem"}{" "}
          a nenhum save seu.
        </p>
      )}
      {report.failed.map((f) => (
        <p key={f.title} className="text-danger">
          <span className="font-medium">{f.title}:</span> {f.reason}
        </p>
      ))}
    </div>
  );
}
