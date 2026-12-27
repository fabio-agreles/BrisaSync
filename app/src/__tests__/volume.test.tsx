import "@testing-library/jest-dom/vitest";
import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { VolumePorDia } from "../components/VolumePorDia";
import { definirIdioma } from "../lib/i18n";
import type { DiaDeVolume } from "../lib/types";
import { nomeDoDia, resumirVolume } from "../lib/volume";

const HOJE = new Date(2026, 11, 24, 0, 5);

const dia = (nome: string, bytes: number, enviados = 0, recebidos = 0, conta = "Google"): DiaDeVolume => ({
  dia: nome,
  conta,
  bytes,
  enviados,
  recebidos,
});

afterEach(() => {
  cleanup();
  definirIdioma("pt");
});

describe("resumirVolume", () => {
  it("preenche os dias sem dados com zero e soma as contas no mesmo dia", () => {
    const resumo = resumirVolume(
      [
        dia("2026-12-17", 999), // fora dos 7 dias
        dia("2026-12-18", 10, 1, 0),
        dia("2026-12-24", 5, 0, 2),
        dia("2026-12-24", 100, 3, 0, "OneDrive"),
        dia("2099-01-01", 7777), // relógio que esteve errado
      ],
      7,
      HOJE,
    );
    expect(resumo.dias.map((d) => d.dia)).toEqual([
      "2026-12-18",
      "2026-12-19",
      "2026-12-20",
      "2026-12-21",
      "2026-12-22",
      "2026-12-23",
      "2026-12-24",
    ]);
    expect(resumo.dias.map((d) => d.bytes)).toEqual([10, 0, 0, 0, 0, 0, 105]);
    expect(resumo.total).toEqual({ bytes: 115, enviados: 4, recebidos: 2 });
    expect(resumo.contas).toEqual([
      { conta: "OneDrive", bytes: 100 },
      { conta: "Google", bytes: 15 },
    ]);
    expect(resumo.maior).toBe(105);
  });

  it("vira o mês, o ano e a mudança de horário sem pular nem repetir dia", () => {
    const vistos = Array.from({ length: 400 }, (_, n) => nomeDoDia(new Date(2027, 2, 1, 23, 59), n));
    expect(new Set(vistos).size).toBe(400);
    expect(vistos[1]).toBe("2027-02-28");
    expect(vistos[60]).toBe("2026-12-31");
  });
});

describe("cartão de dados por dia", () => {
  beforeEach(() => localStorage.setItem("brisasync.volumeAberto", "1"));
  const historico = [dia("2026-12-24", 1024 * 1024, 1234, 2), dia("2026-12-01", 3 * 1024 * 1024, 1, 0)];

  it("mostra o total de 7 dias e troca para 30", () => {
    render(<VolumePorDia historico={historico} hoje={HOJE} />);
    const totais = () => screen.getAllByRole("definition").map((item) => item.textContent);
    expect(totais()).toEqual(["1,0 MB", "1.234", "2"]);
    expect(screen.getByRole("button", { name: "7 dias" })).toHaveAttribute("aria-pressed", "true");
    fireEvent.click(screen.getByRole("button", { name: "30 dias" }));
    expect(screen.getByRole("button", { name: "30 dias" })).toHaveAttribute("aria-pressed", "true");
    expect(totais()).toEqual(["4,0 MB", "1.235", "2"]);
  });

  it("a tabela diz o mesmo que as barras, com os dias zerados", () => {
    const { container } = render(<VolumePorDia historico={historico} hoje={HOJE} />);
    const tabela = screen.getByRole("table", { name: "Dados copiados nos últimos 7 dias" });
    const linhas = within(tabela).getAllByRole("row").slice(1);
    expect(linhas).toHaveLength(7);
    expect(linhas[6]).toHaveTextContent("24 de dezembro1,0 MB1.2342");
    expect(linhas[0]).toHaveTextContent("18 de dezembro0 B00");
    const barras = container.querySelector(".volume-barras");
    expect(barras?.querySelectorAll(".tem")).toHaveLength(1);
  });

  it("o valor de cada dia aparece pelo teclado, pelo toque e pelo mouse", () => {
    const { container } = render(<VolumePorDia historico={historico} hoje={HOJE} />);
    const leitura = () => container.querySelector(".volume-leitura")?.textContent;
    const grafico = screen.getByRole("slider", { name: "Dia" });
    expect(grafico).toHaveAttribute("tabindex", "0");
    expect(leitura()).toBe("24/12: 1,0 MB");
    expect(grafico).toHaveAttribute("aria-valuetext", "24 de dezembro: 1,0 MB");
    fireEvent.keyDown(grafico, { key: "ArrowRight" });
    expect(leitura()).toBe("24/12: 1,0 MB");
    fireEvent.keyDown(grafico, { key: "ArrowLeft" });
    expect(leitura()).toBe("23/12: 0 B");
    expect(grafico).toHaveAttribute("aria-valuenow", "6");
    fireEvent.keyDown(grafico, { key: "Home" });
    expect(leitura()).toBe("18/12: 0 B");
    fireEvent.keyDown(grafico, { key: "End" });
    expect(leitura()).toBe("24/12: 1,0 MB");

    // Trocar o período volta para hoje; tocar numa barra a escolhe.
    fireEvent.keyDown(grafico, { key: "Home" });
    fireEvent.click(screen.getByRole("button", { name: "30 dias" }));
    expect(leitura()).toBe("24/12: 1,0 MB");
    const barras = container.querySelectorAll(".volume-dia");
    fireEvent.click(barras[6]);
    expect(leitura()).toBe("01/12: 3,0 MB");
    // O mouse só espia: ao sair, volta o escolhido.
    fireEvent.mouseEnter(barras[29]);
    expect(leitura()).toBe("24/12: 1,0 MB");
    fireEvent.mouseLeave(container.querySelector(".volume-barras")!);
    expect(leitura()).toBe("01/12: 3,0 MB");
  });

  it("separa as contas só quando há mais de uma, mesmo já removida", () => {
    const { container, rerender } = render(<VolumePorDia historico={historico} hoje={HOJE} />);
    expect(container.querySelector(".volume-contas")).toBeNull();
    rerender(
      <VolumePorDia historico={[...historico, dia("2026-12-23", 2048, 1, 0, "Antiga")]} hoje={HOJE} />,
    );
    expect(screen.getByText("Antiga: 2,0 KB")).toBeInTheDocument();
  });

  it("sem histórico explica, sem gráfico nem escolha de período", () => {
    render(<VolumePorDia historico={[]} hoje={HOJE} />);
    // Quem veio da versão anterior já copiou muita coisa.
    expect(screen.getByText(/A contagem começa nesta versão/)).toBeInTheDocument();
    expect(screen.queryByText(/Nada copiado/)).toBeNull();
    expect(screen.queryByRole("slider")).toBeNull();
    expect(screen.queryByRole("table")).toBeNull();
    expect(screen.queryByRole("button", { name: /dias$/ })).toBeNull();
  });

  it("em inglês", () => {
    definirIdioma("en");
    render(<VolumePorDia historico={historico} hoje={HOJE} />);
    expect(screen.getByRole("heading", { name: "Data copied per day" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "30 days" })).toBeInTheDocument();
  });
});
