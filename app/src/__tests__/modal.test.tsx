import "@testing-library/jest-dom/vitest";
import { fireEvent, render, screen } from "@testing-library/react";
import { useState } from "react";
import { describe, expect, it } from "vitest";
import { Modal } from "../components/Modal";

function Exemplo() {
  const [aberto, setAberto] = useState(false);
  return (
    <>
      <button onClick={() => setAberto(true)}>Abrir</button>
      {aberto ? (
        <Modal title="Teste" onClose={() => setAberto(false)} footer={<button>Salvar</button>}>
          <input aria-label="Nome" />
        </Modal>
      ) : null}
    </>
  );
}

describe("Modal", () => {
  it("leva o foco para dentro, prende o Tab e devolve o foco ao fechar", () => {
    render(<Exemplo />);
    const abrir = screen.getByRole("button", { name: "Abrir" });
    abrir.focus();
    fireEvent.click(abrir);

    const nome = screen.getByRole("textbox", { name: "Nome" });
    expect(nome).toHaveFocus();

    // Do último focável, Tab volta ao primeiro (o botão Fechar do cabeçalho).
    const salvar = screen.getByRole("button", { name: "Salvar" });
    salvar.focus();
    fireEvent.keyDown(window, { key: "Tab" });
    expect(screen.getByRole("button", { name: "Fechar" })).toHaveFocus();

    // E Shift+Tab no primeiro vai para o último.
    fireEvent.keyDown(window, { key: "Tab", shiftKey: true });
    expect(salvar).toHaveFocus();

    fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(abrir).toHaveFocus();
  });
});
