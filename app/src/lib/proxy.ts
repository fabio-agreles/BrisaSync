// Validação do proxy de Ajustes, com as mesmas regras de `rede::validar_proxy`
// no Rust. Fica no front também porque os Ajustes são salvos de forma
// otimista: um proxy recusado só no backend deixaria a tela com um valor que
// faria todo ajuste salvo depois ser recusado.

/** `host:porta` sem esquema vale como `http://host:porta` (como o rclone lê). */
export function enderecoDoProxy(proxy: string): string | null {
  const limpo = proxy.trim();
  if (!limpo) return null;
  return limpo.includes("://") ? limpo : `http://${limpo}`;
}

export type ErroDeProxy = "invalido" | "esquema" | null;

/** `null` = pode salvar (vazio também: usa o proxy do sistema). */
export function erroDoProxy(proxy: string): ErroDeProxy {
  const endereco = enderecoDoProxy(proxy);
  if (!endereco) return null;
  let url: URL;
  try {
    url = new URL(endereco);
  } catch {
    return "invalido";
  }
  if (url.protocol !== "http:" && url.protocol !== "https:") return "esquema";
  if (!url.hostname) return "invalido";
  return null;
}
