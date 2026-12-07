import { useT } from "../lib/i18n";
import { Icon } from "./Icons";

export type ToastKind = "info" | "ok" | "error";

export type ToastItem = {
  id: number;
  message: string;
  kind: ToastKind;
};

export function Toasts({
  items,
  onDismiss,
}: {
  items: ToastItem[];
  onDismiss: (id: number) => void;
}) {
  const t = useT();

  const desenhar = (item: ToastItem) => (
    <div key={item.id} className={`toast ${item.kind}`}>
      <span className="toast-icon">
        <Icon
          name={item.kind === "error" ? "alert" : item.kind === "ok" ? "check" : "info"}
          size={16}
        />
      </span>
      <span>{item.message}</span>
      <button onClick={() => onDismiss(item.id)} aria-label={t("Dispensar aviso")}>
        <Icon name="x" size={14} />
      </button>
    </div>
  );

  // As duas regiões existem sempre, mesmo vazias: leitor de tela só anuncia o que
  // entra numa região que já estava na página. Erro usa `alert` (anunciado na
  // hora); ok e info usam `status` (anunciado sem interromper).
  return (
    <div className="toasts">
      <div className="toast-region" role="status" aria-live="polite">
        {items.filter((item) => item.kind !== "error").map(desenhar)}
      </div>
      <div className="toast-region" role="alert">
        {items.filter((item) => item.kind === "error").map(desenhar)}
      </div>
    </div>
  );
}
