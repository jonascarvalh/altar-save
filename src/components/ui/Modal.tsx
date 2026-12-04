import { useEffect, type ReactNode } from "react";
import { createPortal } from "react-dom";

interface ModalProps {
  open: boolean;
  icon?: ReactNode;
  title: string;
  description?: ReactNode;
  children: ReactNode;
  footer?: ReactNode;
  /** Bloqueia fechar com Esc ou clique fora (ex.: durante um download). */
  busy?: boolean;
  onClose: () => void;
}

/** Diálogo genérico no mesmo estilo do ConfirmDialog, para formulários. */
export function Modal({ open, icon, title, description, children, footer, busy, onClose }: ModalProps) {
  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && !busy && onClose();
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, busy, onClose]);

  if (!open) return null;

  // Portal: um ancestral com `transform` (ex.: hover dos cards) prenderia o `fixed` dentro dele.
  return createPortal(
    <div
      className="fixed inset-0 z-50 grid animate-fade-in place-items-center overflow-y-auto bg-black/60 p-6 backdrop-blur-sm"
      onMouseDown={(e) => e.target === e.currentTarget && !busy && onClose()}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-label={title}
        className="w-full max-w-lg animate-slide-up rounded-2xl border border-line-strong bg-surface-2 p-6 shadow-2xl shadow-black/60"
      >
        <div className="flex gap-4">
          {icon && (
            <div className="grid size-10 shrink-0 place-items-center rounded-xl bg-surface-3 text-accent">{icon}</div>
          )}
          <div className="min-w-0 flex-1">
            <h2 className="text-[15px] font-semibold text-fg">{title}</h2>
            {description && <p className="mt-1 text-[13px] leading-relaxed text-muted">{description}</p>}
          </div>
        </div>
        <div className="mt-5">{children}</div>
        {footer && <div className="mt-6 flex justify-end gap-2">{footer}</div>}
      </div>
    </div>,
    document.body,
  );
}
