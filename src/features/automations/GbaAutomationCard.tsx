import { useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { CheckCircle2, FolderOpen, Gamepad2, HardDrive, RotateCcw, Save, Search, TriangleAlert } from "lucide-react";
import { cn } from "@/lib/format";
import { Card, CardHeader } from "@/components/ui/Card";
import { Button } from "@/components/ui/Button";
import { Switch } from "@/components/ui/Switch";
import { TextField } from "@/components/ui/TextField";
import { Badge } from "@/components/ui/Badge";
import { toast } from "@/components/ui/Toaster";
import { api } from "@/lib/api/commands";
import { errorMessage } from "@/lib/api/errors";
import type { GbaSettings, SaveFolderCandidate, SourceInfo } from "@/lib/api/types";
import { useSettings } from "@/stores/settingsStore";
import { useSync } from "@/stores/syncStore";

const DEFAULTS: GbaSettings = { enabled: false, autoSync: true, savesDir: null };

const samePath = (a: string | null, b: string | null) => !!a && !!b && a.toLowerCase() === b.toLowerCase();

export function GbaAutomationCard() {
  const saved = useSettings((s) => s.settings?.gba ?? null);
  const hasCloud = useSettings((s) => !!s.settings?.cloud);
  const watching = useSync((s) => s.watching.gba ?? false);

  const [draft, setDraft] = useState<GbaSettings>(saved ?? DEFAULTS);
  const [detection, setDetection] = useState<SourceInfo | null>(null);
  const [candidates, setCandidates] = useState<SaveFolderCandidate[]>([]);
  const [scanning, setScanning] = useState(false);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (saved) setDraft(saved);
  }, [saved]);

  // Pré-visualiza a detecção sempre que a pasta muda.
  useEffect(() => {
    let cancelled = false;
    const timer = setTimeout(() => {
      api
        .detectGba(draft.savesDir)
        .then((info) => !cancelled && setDetection(info))
        .catch(() => {});
    }, 250);
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [draft.savesDir]);

  const findFolders = async () => {
    setScanning(true);
    try {
      setCandidates(await api.gbaCandidates());
    } catch (e) {
      toast.error("Falha ao procurar pastas", errorMessage(e));
    } finally {
      setScanning(false);
    }
  };

  useEffect(() => {
    void findFolders();
  }, []);

  const dirty = JSON.stringify(draft) !== JSON.stringify(saved ?? DEFAULTS);

  const browse = async () => {
    const dir = await open({ directory: true, title: "Pasta dos saves do mGBA (arquivos .sav)" });
    if (typeof dir === "string") setDraft((d) => ({ ...d, savesDir: dir }));
  };

  const save = async () => {
    setSaving(true);
    try {
      await useSettings.getState().updateGba(draft);
      await Promise.all([useSync.getState().loadLibrary(), useSync.getState().loadWatchStatus()]);
      toast.success("Automação do mGBA salva");
    } catch (e) {
      toast.error("Não foi possível salvar", errorMessage(e));
    } finally {
      setSaving(false);
    }
  };

  return (
    <Card>
      <CardHeader
        icon={<Gamepad2 className="size-4" />}
        title="mGBA · Saves de Game Boy Advance"
        description="Sincroniza o arquivo .sav de cada jogo. Só os .sav: ROMs e save states ficam de fora."
        actions={
          watching ? (
            <Badge tone="success">Monitorando</Badge>
          ) : draft.enabled && draft.autoSync && !hasCloud ? (
            <Badge tone="warning">Aguardando nuvem</Badge>
          ) : (
            <Badge>{draft.enabled ? "Manual" : "Desativado"}</Badge>
          )
        }
      />

      <div className="flex flex-col gap-5 p-5">
        <Switch
          label="Ativar automação"
          description="Lista os saves de GBA na biblioteca e permite sincronizá-los."
          checked={draft.enabled}
          onChange={(enabled) => setDraft((d) => ({ ...d, enabled }))}
        />
        <Switch
          label="Sincronizar automaticamente"
          description="Envia alguns segundos depois que o mGBA grava um save, sincroniza ao abrir o app e baixa novidades quando o emulador é fechado."
          checked={draft.autoSync}
          disabled={!draft.enabled}
          onChange={(autoSync) => setDraft((d) => ({ ...d, autoSync }))}
        />

        <div className="h-px bg-line" />

        <div className="flex items-end gap-2">
          <TextField
            className="flex-1"
            label="Pasta dos saves"
            placeholder="Usar a pasta configurada no mGBA (savegamePath)"
            hint="Por padrão o mGBA grava o .sav ao lado da ROM. Escolha a pasta das ROMs, ou a pasta definida em Configurações → Diretórios do mGBA."
            mono
            value={draft.savesDir ?? ""}
            onValueChange={(v) => setDraft((d) => ({ ...d, savesDir: v || null }))}
          />
          <div className="mb-[22px] flex gap-2">
            <Button icon={<FolderOpen className="size-4" />} onClick={browse}>
              Procurar
            </Button>
            {draft.savesDir && (
              <Button
                variant="ghost"
                icon={<RotateCcw className="size-4" />}
                onClick={() => setDraft((d) => ({ ...d, savesDir: null }))}
                title="Voltar para a pasta configurada no mGBA"
              />
            )}
          </div>
        </div>

        <FolderCandidates
          candidates={candidates}
          current={detection?.savesDir ?? null}
          scanning={scanning}
          onRefresh={findFolders}
          onUse={(dir) => setDraft((d) => ({ ...d, savesDir: dir }))}
        />

        {detection && <DetectionPanel info={detection} />}

        <div className="flex justify-end">
          <Button variant="primary" icon={<Save className="size-4" />} loading={saving} disabled={!dirty} onClick={save}>
            Salvar
          </Button>
        </div>
      </div>
    </Card>
  );
}

const ORIGIN_LABEL = { configured: "Configurada no mGBA", recentRom: "ROM recente" } as const;

function FolderCandidates({
  candidates,
  current,
  scanning,
  onRefresh,
  onUse,
}: {
  candidates: SaveFolderCandidate[];
  current: string | null;
  scanning: boolean;
  onRefresh: () => void;
  onUse: (dir: string) => void;
}) {
  return (
    <div className="flex flex-col gap-2">
      <div className="flex items-center justify-between">
        <p className="text-xs font-medium text-muted">Pastas sugeridas pelo mGBA</p>
        <Button size="sm" variant="ghost" icon={<Search className="size-3.5" />} loading={scanning} onClick={onRefresh}>
          Procurar novamente
        </Button>
      </div>
      {candidates.length === 0 ? (
        <p className="text-xs text-subtle">
          Nenhuma encontrada. O app lê o histórico de ROMs recentes do mGBA: abra um jogo nele e clique em "Procurar
          novamente", ou escolha a pasta manualmente.
        </p>
      ) : (
        candidates.map((c) => {
          const active = samePath(c.dir, current);
          return (
            <div
              key={c.dir}
              className={cn(
                "flex items-center gap-3 rounded-lg border px-3 py-2.5",
                active ? "border-accent/40 bg-accent/5" : "border-line bg-surface-2",
              )}
            >
              <HardDrive className="size-4 shrink-0 text-subtle" />
              <div className="min-w-0 flex-1">
                <div className="flex items-center gap-2">
                  <p className="truncate font-mono text-xs text-fg" title={c.dir}>
                    {c.dir}
                  </p>
                  <Badge tone={c.origin === "configured" ? "accent" : "neutral"}>{ORIGIN_LABEL[c.origin]}</Badge>
                </div>
                <p className="mt-0.5 truncate text-[11px] text-subtle">
                  {c.saves.length > 0 ? c.saves.join(" · ") : "Nenhum .sav ainda"}
                </p>
              </div>
              {active ? (
                <Badge tone="success">Em uso</Badge>
              ) : (
                <Button size="sm" onClick={() => onUse(c.dir)}>
                  Usar esta
                </Button>
              )}
            </div>
          );
        })
      )}
    </div>
  );
}

function DetectionPanel({ info }: { info: SourceInfo }) {
  return (
    <div className="rounded-lg border border-line bg-surface-2 p-4">
      <div className="mb-3 flex items-center gap-2">
        {info.detected ? (
          <CheckCircle2 className="size-4 text-success" />
        ) : (
          <TriangleAlert className="size-4 text-warning" />
        )}
        <p className="text-[13px] font-medium text-fg">{info.detected ? "Pasta de saves encontrada" : "Pasta de saves não definida"}</p>
      </div>
      <dl className="grid grid-cols-[140px_1fr] gap-x-4 gap-y-1.5 text-xs">
        <dt className="text-subtle">Pasta</dt>
        <dd className="truncate font-mono text-muted" title={info.savesDir ?? ""}>
          {info.savesDir ?? "—"}
        </dd>
        <dt className="text-subtle">Config do mGBA</dt>
        <dd className="text-muted">{info.configFound ? "Encontrada" : "Não encontrada"}</dd>
        <dt className="text-subtle">Saves (.sav)</dt>
        <dd className="flex flex-wrap gap-1.5">
          {info.cards.length === 0 ? (
            <span className="text-muted">Nenhum</span>
          ) : (
            info.cards.map((name) => (
              <span key={name} className="rounded bg-tint/5 px-1.5 py-0.5 font-mono text-[11px] text-fg">
                {name}
              </span>
            ))
          )}
        </dd>
      </dl>
      {info.message && <p className="mt-3 text-xs text-warning">{info.message}</p>}
    </div>
  );
}
