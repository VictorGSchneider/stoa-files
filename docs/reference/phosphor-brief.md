# Brief: visual e interação no estilo "Phosphor" para o stoa-files (Rust + Slint)

Fonte: análise estática do Phosphor File Manager (artifact do Claude). A ideia original é "o ranger/ncdu/xxd virando app de desktop". **Não tem CRT de verdade**: nada de curvatura, flicker ou scanlines na tela inteira. O "efeito filme" vem de três coisas: paleta fósforo, cursor em vídeo inverso com brilho e micro-animações que só aparecem quando há trabalho de verdade acontecendo.

## 1. Visual
- **Fonte:** JetBrains Mono em tudo, com pesos 400, 500 e 700, ligaduras desligadas e números tabulares nos tamanhos. O texto base é 13px/1,45. Tamanhos usados: 10,5 (tags), 11,5 (rótulos, status), 12, 12,5 (menus), 17/700 (título do inspetor).
- **Paleta verde (padrão):** fundo `#070a08`, painel `#0a0e0b`, elevado `#0f1511`, linha `#18221c` / `#223029`. Tinta `#d3e9da`, dim `#92ab9b`, faint `#758c7d`, ghost `#3d4f44`. Acento fósforo `#62f5a0`, fósforo-2 `#3fcf7f` e hover `#86ffb9`. Texto sobre o acento: `#03140a`. Seleção inativa `#132219`, marcado `#0f2a1b`. Ciano `#86dcec` (mídia `#5aa9b8`), âmbar `#f3b862` (chaves e perigo), vermelho `#ff7a6b`.
- **Temas alternativos:** amber (`#ffba5c` sobre `#0b0907`), ice (`#78d0ff` sobre `#06090c`) e mono (`#ebece8` sobre `#080808`). Cada um redefine o conjunto inteiro de tokens.
- **Efeitos:** o glow é só `box-shadow 0 0 14px` do acento a 22% no cursor ativo e 0 0 6–8px nos pontos "live" e no caret. O caret do prompt é um bloco de 7×15 que pisca a 1,1s em steps. Bordas de 1px; raios de 4–6px (10px nos diálogos). Sombra dos flutuantes: `0 10–14px 30–40px rgba(0,0,0,.5–.6)`.
- **Transparência ("glass"):** um slider de 0–100 (padrão 10) controla a tinta: `tint = 100 − 96·glass/100`, e os painéis usam tint − 8. Menus e toasts ficam com 90% e blur de 18px. Só vale no macOS e desliga com "Reduce Transparency".
- **Layout:** é um grid. Barra superior de 44px, faixa de abas de 32px (só aparece com 2 abas ou mais), área principal e status de 30px. A área principal divide em sidebar de 200px | colunas | inspetor de 384px. Abaixo de 1100px: 172/340. Abaixo de 900px a sidebar some e o inspetor fica com 300. Abaixo de 640px sobra só a coluna ativa.
- **Densidade:** small 22px/12, regular 26px/13, large 31px/14,5 (altura da linha/fonte).

## 2. Regiões e controles
- **Topo:** voltar/avançar (ícones de 28px) e uma **barra de caminho em forma de prompt**: `user@host:~/a/b $`. Cada segmento é clicável e ganha sublinhado no hover; a dica ⌘L aparece no hover. Com ⌘L vira input com completar por Tab.
- **Abas:** de 96 a 220px, com o × visível só no hover ou na aba ativa. A ativa tem fundo `bg` e um sublinhado interno de 1px no acento.
- **Sidebar:** seções Places (glifos `~ ▭ ▤ ↓ ◇ ▨ ♪`), Pinned (`#`) e raízes/drives (`/`). Embaixo fica o volume: "X available", uma barra de 3px com o % usado e "Y capacity".
- **Colunas Miller:** a largura é `largura/floor(largura/228)`. O cabeçalho de 34px traz o nome da pasta, o filtro e um botão "measure" (du). A linha tem um grid `30px | nome | tamanho`. A tag de tipo vai em texto: `dir src txt img vid aud doc arc dat key app bin`. Pastas usam fósforo-2, mídia ciano e chaves âmbar. Nomes longos são cortados **no meio** e preservam os últimos 9–12 caracteres. Pastas terminam em "/" e links em "→". O maior arquivo da pasta ganha o tamanho em fósforo-2, e os que têm ≥¼ do maior aparecem em tinta normal.
- **Inspetor:** nome e subtítulo no topo. Depois o preview (texto com números de linha, imagem sobre xadrez de 16px, hexdump com o magic em âmbar, abas text/hex/strings). Em seguida: "Byte histogram" com entropia em bits/byte e veredito/assinatura, "Info" (size, created, modified, mode, where), SHA-256 com campo "expected" e verificação, e os botões Open / Reveal / Copy path / Rename / Trash. Quando o foco é uma pasta, mostra o treemap squarified "Space map" (clicar num bloco abre a pasta) e "By kind" (barra de composição com legenda).
- **Status:** "N items · M folders · tamanho in K files · sort name", com dicas `space look · / filter · ⌘F find · : command · ? keys`.
- **Diálogos:** Keys (`?`), Settings (⌘,), confirmação, Quick Look (overlay `rgba(3,5,4,.72)` com caixa de até 980px) e toast centralizado embaixo (4,2s; 6s quando é erro).
- **Atalhos:** ↑↓/jk move; →←/lh entra/sai; ⏎ abre; espaço faz quick look; `/` filtra a coluna; ⌘F busca recursiva; `:` linha de comando; ⇧↑↓ e ⌘clique marcam; ⌘A marca tudo; ⌘⏎ ou F2 renomeia; ⇧⌘N cria pasta; ⌘D duplica; ⌘⌫ manda pra lixeira; ⌘Z desfaz; ⌘C copia o caminho; ⌘P fixa; ⇧S troca a ordenação; ⇧⌘. mostra ocultos; ⌘[ ⌘] navega o histórico; ⌘T/⌘W abre e fecha aba; ⌃Tab troca de aba; `` ` `` abre o terminal aqui (⌃` de qualquer lugar). Digitar letras faz type-ahead, que zera depois de 700ms.

## 3. Interações
- **Abrir pasta:** basta mover o cursor (clique simples ou seta) até uma pasta para a **próxima coluna abrir à direita** como preview. Com movimento rápido (<120ms entre passos), o preview espera 110ms. Duplo clique, ⏎ ou → passam o foco para essa coluna. Arquivos abrem no app padrão. **Não há expansão inline em árvore**: a hierarquia é só por colunas. A coluna-filha desatualizada vai a opacidade 0,4 depois de 160ms, e clicar nela a reativa.
- **Seleção:** o cursor ativo fica em vídeo inverso (fundo fósforo, texto escuro, peso 500, glow). Em colunas inativas o cursor usa `#132219`. Os marcados levam `*` e o nome em fósforo.
- **Renomear:** é inline na linha, com input de borda fósforo.
- **Arrastar:** mover; Ctrl/⌥ copia. Os alvos ganham contorno de 1px (sólido na linha, tracejado na sidebar).
- **Menu de contexto:** abre com clip-path de cima pra baixo em 0,1s e mostra o atalho à direita. A opção ativa fica com fundo fósforo e as perigosas em vermelho. Itens de um arquivo: Open, Quick Look, Open in New Tab, Open Terminal Here, Reveal, Rename, Duplicate, Copy Path, SHA-256, Pin, Measure with du, Move to Trash. No espaço vazio: New Folder, New Tab, Find Here, Terminal, Measure, Copy Path, Sort by…, Dotfiles, Settings.
- **Linha de comando (`:`):** ocupa o lugar da status bar e lista sugestões acima dela. Comandos: `cd mkdir touch mv cp rm find open reveal sort hidden pin du sha strings tab settings term undo`.
- **Terminal:** uma gaveta xterm sobe por baixo das colunas (42% de altura, mínimo 160px, redimensionável pela barra, transição de 0,14s) já no diretório atual. Depois de comandos, a pasta recarrega em cerca de 900ms.
- **Animações:** a regra é "só se move o que reporta trabalho". Linhas novas entram com fade e −6px em 0,26s, escalonadas 12ms por linha (até 40). Ao entrar, glow de 0,24s. No preview, uma scanline de 1px desce em 0,22s. As barras do histograma crescem em 0,12s com delay de 0,55ms por barra. O tamanho medido pisca em fósforo por 0,6s. Leitura em andamento mostra uma barra sweep de 1s. Tudo isso desliga com a opção "Animation: Off" ou com prefers-reduced-motion.

## 4. Dados
Nome, tipo, tamanho (o de pasta vem do du sob demanda, ou então da contagem de itens), datas de criação e modificação, modo, links, ocultos, entropia e assinatura por magic bytes, SHA-256, espaço livre e total do volume (`df -Pk`; no Mac, NSURLVolume…Capacity), além do nome do volume.

## 5. Capacidades do host
`fs` (readdir, stat, lstat, readFile, open, rename, copyFile, mkdir, rm, rmdir), `shell` (openPath, showItemInFolder, trashItem), `childProcess.exec` (du, df, stat, find/mdfind, shasum, env), `pty.spawn`, `os.platform/info`, `permissions`, `window`, `Menu.setApplicationMenu`, clipboard.

## 6. Pro stoa-files
**Vale trazer:** os tokens de cor e o sistema de temas; mono em tudo, com a escala de 3 densidades; colunas Miller com preview por debounce; o cursor em vídeo inverso; o corte de nome pelo meio; tags de tipo em texto em vez de ícones; o prompt-path clicável; a linha `:` com sugestões; a status bar com dicas; o mapa completo de atalhos e o type-ahead; o inspetor com Info, hexdump e SHA; o measure via du sob demanda; o destaque do maior arquivo; a barra de volume; a gaveta de terminal (fase posterior).

**Não cabe (ou fica opcional e desligado):** glass com blur, inviável no renderer software; glows com blur grande (no máximo uma borda clara de 1px); scanline, mask e animações escalonadas por linha, que custam quadro no software renderer (deixe só fade curto ou nada, com "Animation: Off" como padrão em hardware antigo); treemap e histograma ao vivo a cada movimento do cursor (só sob demanda); thumbnails de imagem grandes; xterm completo antes do núcleo estar pronto.
