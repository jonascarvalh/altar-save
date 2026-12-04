import type { UnitView } from "@/lib/api/types";

/** Textos e recursos de cada fonte na biblioteca. Uma fonte nova só precisa de uma entrada aqui. */
export interface SourceUi {
  /** Nome do emulador, usado em frases como "aguarda o PCSX2 ser fechado". */
  emulator: string;
  kicker: string;
  /** Texto grande de fundo do banner. */
  watermark: string;
  disabledTitle: string;
  disabledDescription: string;
  notFoundTitle: string;
  notFoundDescription: string;
  emptyTitle: string;
  emptyDescription: (savesDir: string | null) => string;
  groupSubtitle: (units: UnitView[]) => string;
  /** Permite escolher a capa do jogo pela interface (por URL, arquivo ou JSON). */
  editableCovers: boolean;
}

const plural = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;

export const SOURCE_UI: Record<string, SourceUi> = {
  pcsx2: {
    emulator: "PCSX2",
    kicker: "Automação · Memory cards",
    watermark: "PS2",
    disabledTitle: "Automação do PCSX2 desativada",
    disabledDescription: "Ative a automação para listar e sincronizar seus memory cards.",
    notFoundTitle: "PCSX2 não encontrado",
    notFoundDescription: "Informe a pasta de dados do PCSX2 nas automações.",
    emptyTitle: "Nenhum memory card encontrado",
    emptyDescription: (dir) =>
      `Nenhum memory card em ${dir ?? "memcards"}. Jogue algo no PCSX2 ou sincronize para baixar da nuvem.`,
    groupSubtitle: (units) =>
      units.some((u) => u.kind === "directory")
        ? `Memory card em pasta · ${plural(units.length, "jogo", "jogos")}`
        : "Memory card em arquivo",
    editableCovers: false,
  },
  gba: {
    emulator: "mGBA",
    kicker: "Automação · Saves de GBA",
    watermark: "GBA",
    disabledTitle: "Automação do mGBA desativada",
    disabledDescription: "Ative a automação para sincronizar os saves (.sav) dos seus jogos de Game Boy Advance.",
    notFoundTitle: "Pasta de saves do mGBA não definida",
    notFoundDescription: "Escolha a pasta onde o mGBA grava os .sav nas automações.",
    emptyTitle: "Nenhum save de GBA encontrado",
    emptyDescription: (dir) =>
      `Nenhum .sav em ${dir ?? "a pasta escolhida"}. O mGBA só cria o arquivo depois que o jogo salva (o save do jogo, não o save state). Ou sincronize para baixar da nuvem.`,
    groupSubtitle: (units) => plural(units.length, "save", "saves"),
    editableCovers: true,
  },
};

export const FALLBACK_SOURCE_UI: SourceUi = {
  emulator: "o emulador",
  kicker: "Automação",
  watermark: "",
  disabledTitle: "Automação desativada",
  disabledDescription: "Ative a automação para listar e sincronizar seus saves.",
  notFoundTitle: "Pasta de saves não encontrada",
  notFoundDescription: "Informe a pasta nas automações.",
  emptyTitle: "Nenhum save encontrado",
  emptyDescription: () => "Nenhum save encontrado. Sincronize para baixar da nuvem.",
  groupSubtitle: (units) => plural(units.length, "save", "saves"),
  editableCovers: false,
};

export const sourceUi = (sourceId: string): SourceUi => SOURCE_UI[sourceId] ?? FALLBACK_SOURCE_UI;
