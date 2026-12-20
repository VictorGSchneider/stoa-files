# Spikes

## Popups e DnD no Slint 1.19 (Wayland/niri) — 2026-12-20

Código: `spikes/popups-dnd/` (descartável).

| Item | Resultado (leitura da fonte do Slint 1.19.1 / winit 0.30.13) | Confirmação de Vick |
|---|---|---|
| Menu de contexto com submenus | `ContextMenuArea` + `Menu` aninhado existem; submenus nativos do Slint | pendente |
| Lista de 100.000 linhas | `ListView` virtualiza; o limite de ~32.000 px do renderer de software segue valendo → lista janelada em Rust (Task 6) | pendente |
| DnD interno (`DragArea` → `DropArea`) | existe, com `data-transfer` (texto, imagem, caminhos) | pendente |
| Drop vindo de outro app (Thunar, navegador) | **não existe no Wayland**: o winit 0.30 só gera `DroppedFile` em X11/Windows/macOS, e o backend winit do Slint não trata drop externo | pendente |
| Arrastar para outro app | idem, não existe | — |

**Decisão (Vick: "crie o dropped file se necessário"):** implementar o DnD externo por conta própria, na Fase 2:
- Um módulo `gui/src/wl_dnd.rs` que pega o `wl_display` e o `wl_surface` da janela (raw-window-handle do Slint/winit), abre uma fila de eventos própria com `wayland-client` na mesma conexão e escuta `wl_data_device` do seat.
- Entrada: aceita `text/uri-list` e devolve à UI um `DroppedFiles { paths, x, y, action }`. A UI decide o alvo (pasta sob o cursor ou pasta atual), e a operação vai para a fila de cópia/movimento.
- Saída: inicia um `wl_data_source` com `text/uri-list` (copy/move) quando um `DragArea` da lista sai da janela.
- Plano B, se a fila compartilhada brigar com o winit: copiar/colar com `wl-copy`/`wl-paste` (`text/uri-list`), que funciona sem DnD.

Para confirmar o resto: `SLINT_BACKEND=winit-software cargo run --manifest-path spikes/popups-dnd/Cargo.toml` e anotar aqui o que funcionou.
