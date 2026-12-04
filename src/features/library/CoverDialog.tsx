import { useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { ImageIcon, ImagePlus, Link2, Trash2 } from "lucide-react";
import { Button } from "@/components/ui/Button";
import { Modal } from "@/components/ui/Modal";
import { TextField } from "@/components/ui/TextField";
import { toast } from "@/components/ui/Toaster";
import { api } from "@/lib/api/commands";
import { errorMessage } from "@/lib/api/errors";
import type { UnitView } from "@/lib/api/types";
import { useSync } from "@/stores/syncStore";

type Action = "url" | "file" | "clear";

/** Define a capa de um jogo por URL ou arquivo. A imagem é copiada para o app. */
export function CoverDialog({ open: isOpen, unit, onClose }: { open: boolean; unit: UnitView; onClose: () => void }) {
  const [url, setUrl] = useState("");
  const [action, setAction] = useState<Action | null>(null);
  const [error, setError] = useState<string | null>(null);
  const busy = action !== null;

  const run = async (kind: Action, work: () => Promise<void>, done: string) => {
    setAction(kind);
    setError(null);
    try {
      await work();
      await useSync.getState().loadLibrary();
      toast.success(done, unit.title);
      setUrl("");
      onClose();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setAction(null);
    }
  };

  const applyUrl = () => run("url", () => api.setCoverFromUrl(unit.id, url), "Capa atualizada");

  const pickFile = async () => {
    const file = await open({
      multiple: false,
      title: `Capa de ${unit.title}`,
      filters: [{ name: "Imagem", extensions: ["png", "jpg", "jpeg", "webp", "gif"] }],
    });
    if (typeof file === "string") await run("file", () => api.setCoverFromFile(unit.id, file), "Capa atualizada");
  };

  const clear = () => run("clear", () => api.clearCover(unit.id), "Capa removida");

  return (
    <Modal
      open={isOpen}
      icon={<ImageIcon className="size-5" />}
      title={`Capa de "${unit.title}"`}
      description="Cole o link direto da imagem ou escolha um arquivo. A imagem é guardada neste computador, então não depende mais do link."
      busy={busy}
      onClose={() => !busy && onClose()}
      footer={
        <Button variant="ghost" onClick={onClose} disabled={busy}>
          Fechar
        </Button>
      }
    >
      <div className="flex gap-4">
        <div className="grid h-32 w-24 shrink-0 place-items-center overflow-hidden rounded-lg border border-line bg-surface">
          {unit.coverPath ? (
            <img src={convertFileSrc(unit.coverPath)} alt="" className="size-full object-cover" />
          ) : (
            <ImageIcon className="size-6 text-subtle" />
          )}
        </div>

        <div className="flex min-w-0 flex-1 flex-col gap-3">
          <div className="flex items-end gap-2">
            <TextField
              className="flex-1"
              label="URL da imagem"
              placeholder="https://site.com/capa.png"
              mono
              value={url}
              disabled={busy}
              onValueChange={(v) => {
                setUrl(v);
                setError(null);
              }}
              onKeyDown={(e) => e.key === "Enter" && url.trim() && !busy && void applyUrl()}
              error={error}
              autoFocus
            />
            <Button
              variant="primary"
              className="mb-[22px]"
              icon={<Link2 className="size-4" />}
              loading={action === "url"}
              disabled={!url.trim() || busy}
              onClick={applyUrl}
            >
              Baixar
            </Button>
          </div>

          <div className="flex flex-wrap gap-2">
            <Button
              icon={<ImagePlus className="size-4" />}
              loading={action === "file"}
              disabled={busy}
              onClick={() => void pickFile()}
            >
              Escolher arquivo…
            </Button>
            {unit.coverPath && (
              <Button
                variant="danger"
                icon={<Trash2 className="size-4" />}
                loading={action === "clear"}
                disabled={busy}
                onClick={clear}
              >
                Remover capa
              </Button>
            )}
          </div>
        </div>
      </div>
    </Modal>
  );
}
