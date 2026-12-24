import type { DiaDeVolume } from "./types";

export type Somado = { bytes: number; enviados: number; recebidos: number };

/** `AAAA-MM-DD` de `atras` dias antes de `hoje`, na data do computador, como o motor grava. */
export function nomeDoDia(hoje: Date, atras = 0): string {
  // Pelo calendário, ao meio-dia: um dia de 23 ou 25 horas não pula nem repete.
  const dia = new Date(hoje.getFullYear(), hoje.getMonth(), hoje.getDate() - atras, 12);
  const dois = (n: number) => String(n).padStart(2, "0");
  return `${dia.getFullYear()}-${dois(dia.getMonth() + 1)}-${dois(dia.getDate())}`;
}

/** A data de um `AAAA-MM-DD`, ao meio-dia daqui. */
export function dataDoDia(nome: string): Date {
  const [ano, mes, dia] = nome.split("-").map(Number);
  return new Date(ano, mes - 1, dia, 12);
}

/**
 * Os `quantos` dias até hoje, do mais antigo ao mais novo, com zero nos dias sem
 * dados, e o total de cada conta, da maior para a menor. Um dia no futuro (relógio
 * que esteve errado) fica de fora.
 */
export function resumirVolume(historico: DiaDeVolume[], quantos: number, hoje: Date) {
  const vazio = (): Somado => ({ bytes: 0, enviados: 0, recebidos: 0 });
  const somar = (soma: Somado, parte: Somado) => {
    soma.bytes += parte.bytes;
    soma.enviados += parte.enviados;
    soma.recebidos += parte.recebidos;
  };
  const dias = Array.from({ length: quantos }, (_, n) => ({
    dia: nomeDoDia(hoje, quantos - 1 - n),
    ...vazio(),
  }));
  const porDia = new Map(dias.map((dia) => [dia.dia, dia]));
  const porConta = new Map<string, number>();
  const total = vazio();
  for (const parte of historico) {
    const dia = porDia.get(parte.dia);
    if (!dia) continue;
    somar(dia, parte);
    somar(total, parte);
    porConta.set(parte.conta, (porConta.get(parte.conta) ?? 0) + parte.bytes);
  }
  const contas = [...porConta]
    .map(([conta, bytes]) => ({ conta, bytes }))
    .sort((a, b) => b.bytes - a.bytes);
  return { dias, total, contas, maior: Math.max(0, ...dias.map((dia) => dia.bytes)) };
}
