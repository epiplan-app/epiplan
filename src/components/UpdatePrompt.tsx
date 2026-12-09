import { useRef } from "react";
import { ArrowUpCircle, ExternalLink } from "lucide-react";
import { renderMarkdown } from "../lib/markdown";
import type { InstallState } from "../lib/updates";
import type { UpdateInfo } from "../lib/types";
import { api } from "../lib/api";
import { Bar, Button, IconTile, useDialogFocus } from "./ui";

/** What the main button says and what happens next, for each kind of device. */
const WAY = {
  linux: { button: "Installer et redémarrer", after: "L'appli redémarre toute seule dans un instant." },
  android: {
    button: "Télécharger et installer",
    after: "Confirme l'installation dans la fenêtre d'Android. Elle remplace cette version, sans rien perdre.",
  },
  ios: {
    button: "Ouvrir dans SideStore",
    after: "SideStore s'ouvre et installe la nouvelle version. Si rien ne s'ouvre, ouvre SideStore à la main et choisis le fichier de la release.",
  },
  other: { button: "", after: "" },
} as const;

/** "Nouvelle mise à jour trouvée": install now, later, or skip this version. */
export function UpdatePrompt({
  update,
  install,
  onInstall,
  onLater,
  onSkip,
}: {
  update: UpdateInfo;
  install: InstallState;
  onInstall: () => void;
  onLater: () => void;
  onSkip: () => void;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const installing = install.step === "installing";
  useDialogFocus(ref, installing ? () => undefined : onLater);
  const way = WAY[update.platform];
  const canInstall = update.hasFile && way.button !== "";
  const percent = install.step === "installing" && install.total > 0 ? (install.done / install.total) * 100 : 0;

  return (
    <div
      role="presentation"
      className="fixed inset-0 z-50 grid place-items-center bg-black/60 p-4 backdrop-blur-[2px]"
      onMouseDown={(e) => e.target === e.currentTarget && !installing && onLater()}
    >
      <div
        ref={ref}
        role="dialog"
        aria-modal="true"
        aria-label="Nouvelle mise à jour"
        tabIndex={-1}
        className="popup-in flex max-h-[85vh] w-full max-w-md flex-col gap-4 overflow-hidden rounded-[20px] bg-card p-6 shadow-overlay outline-none"
      >
        <div className="flex items-center gap-3">
          <IconTile tone="accent">
            <ArrowUpCircle className="size-5" aria-hidden />
          </IconTile>
          <div className="min-w-0">
            <h2 className="text-lg font-bold tracking-tight text-fg">Nouvelle mise à jour trouvée</h2>
            <p className="text-[13px] text-muted">
              Epiplan {update.version} est disponible (tu as la {update.current}).
            </p>
          </div>
        </div>

        {update.notes && (
          <div className="min-h-0 flex-1 space-y-2 overflow-y-auto rounded-[14px] bg-card-2 p-3 text-[13px] text-fg-2">
            {renderMarkdown(update.notes)}
          </div>
        )}

        {install.step === "installing" && (
          <div className="space-y-1.5">
            <Bar value={percent} label="Téléchargement de la mise à jour" />
            <p className="text-xs text-muted">
              {install.total > 0 ? `Téléchargement… ${Math.round(percent)} %` : "Téléchargement…"}
            </p>
          </div>
        )}
        {install.step === "handed" && <p className="text-[13px] text-muted">{way.after}</p>}
        {install.step === "error" && (
          <p role="alert" className="rounded-[14px] bg-danger-soft px-3 py-2 text-[13px] text-danger-soft-foreground">
            {install.message}
          </p>
        )}
        {!update.hasFile && (
          <p className="text-[13px] text-muted">Cette version n'a pas encore de fichier pour cet appareil : ouvre la page de la release.</p>
        )}

        <div className="flex flex-col gap-2">
          {canInstall && install.step !== "handed" && (
            <Button variant="primary" onClick={onInstall} disabled={installing} className="w-full">
              {installing ? "Installation…" : install.step === "error" ? "Réessayer" : way.button}
            </Button>
          )}
          <div className="flex gap-2">
            <Button variant="neutral" onClick={onLater} disabled={installing} className="flex-1">
              {install.step === "handed" ? "Fermer" : "Plus tard"}
            </Button>
            {install.step !== "handed" && (
              <Button variant="ghost" onClick={onSkip} disabled={installing} className="flex-1">
                Ignorer cette version
              </Button>
            )}
          </div>
          <Button variant="ghost" size="sm" onClick={() => void api.updateOpenPage().catch(() => undefined)} className="self-center">
            <ExternalLink className="size-3.5" aria-hidden />
            Voir la release sur GitHub
          </Button>
        </div>
      </div>
    </div>
  );
}
