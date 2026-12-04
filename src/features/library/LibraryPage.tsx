import { useMemo } from "react";
import { useNavigate } from "react-router";
import { FolderSearch, Gamepad2, Loader2, Settings2 } from "lucide-react";
import { Page } from "@/components/ui/PageHeader";
import { Button } from "@/components/ui/Button";
import { EmptyState } from "@/components/ui/EmptyState";
import { useSync } from "@/stores/syncStore";
import type { SourceOverview, UnitView } from "@/lib/api/types";
import { SourceHero } from "./SourceHero";
import { sourceUi } from "./sources";
import { UnitCard } from "./UnitCard";

export function LibraryPage() {
  const library = useSync((s) => s.library);
  const loaded = useSync((s) => s.libraryLoaded);

  if (!loaded) {
    return (
      <div className="grid h-full place-items-center text-muted">
        <Loader2 className="size-6 animate-spin" />
      </div>
    );
  }

  return (
    <Page>
      {library.map((source) => (
        <SourceSection key={source.info.id} source={source} />
      ))}
    </Page>
  );
}

function SourceSection({ source }: { source: SourceOverview }) {
  const navigate = useNavigate();
  const groups = useMemo(() => groupUnits(source.units), [source.units]);
  const ui = sourceUi(source.info.id);

  return (
    <section className="flex flex-col gap-6">
      <SourceHero source={source} />

      {!source.enabled ? (
        <EmptyState
          icon={<Settings2 className="size-5" />}
          title={ui.disabledTitle}
          description={ui.disabledDescription}
          action={<Button onClick={() => navigate("/automations")}>Abrir automações</Button>}
        />
      ) : !source.info.detected ? (
        <EmptyState
          icon={<FolderSearch className="size-5" />}
          title={ui.notFoundTitle}
          description={source.info.message ?? ui.notFoundDescription}
          action={<Button onClick={() => navigate("/automations")}>Configurar pasta</Button>}
        />
      ) : source.units.length === 0 ? (
        <EmptyState
          icon={<Gamepad2 className="size-5" />}
          title={ui.emptyTitle}
          description={ui.emptyDescription(source.info.savesDir)}
        />
      ) : (
        groups.map(([group, units]) => (
          <UnitGroup key={group} name={group} subtitle={ui.groupSubtitle(units)} units={units} />
        ))
      )}
    </section>
  );
}

function UnitGroup({ name, subtitle, units }: { name: string; subtitle: string; units: UnitView[] }) {
  const tags = [...new Set(units.flatMap((u) => u.tags))];

  return (
    <div className="flex flex-col gap-3">
      <div className="flex items-center gap-3">
        <h2 className="text-sm font-semibold text-fg">{name}</h2>
        <span className="text-xs text-subtle">{subtitle}</span>
        {tags.map((t) => (
          <span key={t} className="rounded bg-accent/10 px-1.5 py-0.5 text-[10px] font-semibold text-accent">
            {t}
          </span>
        ))}
        <div className="h-px flex-1 bg-line" />
      </div>
      <div className="grid grid-cols-[repeat(auto-fill,minmax(240px,1fr))] gap-4">
        {units.map((unit) => (
          <UnitCard key={unit.id} unit={unit} />
        ))}
      </div>
    </div>
  );
}

function groupUnits(units: UnitView[]): [string, UnitView[]][] {
  const map = new Map<string, UnitView[]>();
  for (const unit of units) {
    const list = map.get(unit.group) ?? [];
    list.push(unit);
    map.set(unit.group, list);
  }
  return [...map.entries()];
}
