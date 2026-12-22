# stoa-files — design

Data: 2026-12-20. Nome provisório: `stoa-files`. Repositório novo: `~/Development/stoa-files`.

## Intenção

Um gerenciador de arquivos próprio do StoaLinux que substitua o Thunar no uso diário. Ele parte de três referências:

- **Thunar**: a base sólida. Navegação, operações de arquivo, custom actions e renomear em lote.
- **Phosphor** (demo do Felix Rieseberg): a cara e a velocidade. Visual "de filme", fonte mono, abas, paleta de comandos, copiar caminho e transparência.
- **Sift** (`stoa-sift`, já no StoaLinux): regras por pasta com prévia e desfazer, agora dentro do gerenciador em vez de pendurado como plugin.

O motivo de não ficar com Thunar + `thunar-stoa.c`: Vick quer colunas e dados bem mais personalizáveis, quer o tamanho das pastas visível sem abrir e quer configurações de visão salvas por pasta. O Thunar não faz nada disso direito.

## Objetivos

1. **Navegação**: abas, voltar/avançar/subir, barra de caminho editável, barra lateral com locais, favoritos, montagens (GIO/gvfs) e lixeira.
2. **Visões**: lista detalhada (a principal), ícones e compacta.
3. **Colunas personalizáveis**: um seletor de colunas, com ordem, largura, ordenação e visibilidade.
   - Colunas prontas: nome, tamanho, **tamanho recursivo** (pastas), nº de itens, modificado, criado, acessado, permissões, dono/grupo, tipo MIME, extensão, dimensões de imagem, duração de mídia, status git e regra do Sift que casa com o arquivo.
   - Colunas do usuário: um comando de shell com `{path}`. A saída é a primeira linha de stdout, roda com timeout e fica em cache por (path, mtime).
4. **Configuração por pasta**: visão, colunas, ordenação, ocultos e zoom são salvos para aquela pasta. Abrir outra pasta não muda nada. Uma pasta sem configuração herda o padrão global, que é editável. Existe um "aplicar às subpastas" explícito.
5. **Tamanho das pastas sem abrir**: um índice em segundo plano (detalhes abaixo).
6. **Ferramentas nativas (no lugar das custom actions do Thunar)**. Decidido por Vick: o que hoje é custom action no Thunar vira recurso nativo do stoa-files, com tela própria em Slint e lógica em Rust. Não é um script `yad`/bash chamado de fora. As 10 actions de hoje (`~/.config/Thunar/uca.xml`) e o substituto de cada uma:
   - **Renomear em lote** (substitui `stoa-rename`): tela com regex/buscar-substituir, numeração, maiúsc/minúsc e data. Mostra prévia ao vivo de antes → depois, detecta conflitos e tem desfazer.
   - **Locksmith** (substitui `stoa-locksmith`, que usa `lsof`), no modelo do File Locksmith do PowerToys:
     - Seleção de arquivos ou pastas, com as pastas varridas recursivamente.
     - Varre `/proc/*/fd`, `cwd`, `exe`, `root` e `maps` (mmap) em Rust, sem `lsof`.
     - Lista os processos com nome, PID, usuário, comando e quais caminhos cada um segura (expansor com detalhes).
     - "Encerrar processo" manda SIGTERM e, se não resolver depois de alguns segundos, SIGKILL com confirmação.
     - Processos encerrados saem da lista sozinhos e existe um botão Recarregar.
     - Processos de outros usuários não ficam visíveis sem root. Um botão "Varrer como administrador" roda só a varredura, somente leitura, via `pkexec stoa-files-locksmith --json` e avisa antes que vai pedir senha. Matar processo de outro usuário fica fora da v1.
     - Uma CLI `stoa-files-locksmith <paths…>` com `--json`, `--kill`, `--wait` e `--timeout <ms>` (exit 1 no timeout), com a mesma semântica do PowerToys.
   - **Compactar / Extrair** (substitui `stoa-archive`): diálogo nativo com formato (zip, tar.gz, tar.xz, tar.zst, 7z), nível e nome. Extrai para uma subpasta com o nome do arquivo, mostra progresso na fila de operações e permite cancelar. Implementação de quem constrói: crates Rust (`zip`, `tar` + `flate2`/`xz2`/`zstd`) para o comum e `7z`/`unrar` como processo para 7z/rar.
   - **Redimensionar imagem** (substitui `stoa-resize`): diálogo com predefinições, % ou px e formato de saída, com prévia de tamanho resultante. Usa a crate `image`. Nunca sobrescreve: gera um sufixo ou uma pasta nova.
   - **Extrair texto (OCR)** (substitui `stoa-ocr`): roda `tesseract` como processo, com idiomas por+eng. O resultado aparece num painel com "copiar" e "salvar .txt".
   - **Abrir terminal aqui** (`Ctrl+'`): abre na pasta o **terminal disponível no sistema** (decidido por Vick), nesta ordem: `xdg-terminal-exec` → `$TERMINAL` → o primeiro instalado entre kitty, foot, wezterm, gnome-terminal, konsole, xfce4-terminal e xterm. A opção pode ser fixada nas configurações. O terminal acoplado fica para a fase 2.
   - **Drive offline** (substitui `stoa-drive-pin`/`unpin`/`emblems`): dentro de `~/Drive/<remote>` existe uma coluna e um ícone "offline / só na nuvem", calculados direto do cache VFS do rclone (`~/.cache/rclone/vfs/<remote>/`), sem emblema `gio`. "Disponibilizar offline" e "Remover cópia offline" ficam no menu de contexto. O "Sync emblems" deixa de existir porque o estado é lido ao vivo.
   - **Comandos do usuário (minha decisão)**: continua existindo um mecanismo simples para comandos próprios no menu de contexto (`actions.toml`, com `%f`/`%F`/`%d`, filtro por tipo e padrão). É o mesmo motor das colunas de comando, e não tem importador do `uca.xml`.
7. **Tudo que já existe no StoaLinux para arquivos vira nativo** (decidido por Vick). Port em Rust dentro do stoa-files, sem chamar os scripts Python:
   - **Sift**: regras por pasta (condições: tipos, padrão de nome, idade, tamanho; ações: renomear com template `{name} {ext} {type} {year} {month} {day} {date}` e mover), prévia, execução, desfazer e histórico. Mantém as mesmas promessas: nunca sobrescreve (`nome (2)`), não toca pastas, links, ocultos, downloads parciais nem arquivos mudados há menos de 10 s, e grava no journal antes de mover. Tem um painel por pasta ("N regras, M arquivos seriam movidos") e um editor de regras nativo, que substitui o app GTK. O vigia vira o binário `stoa-files-sift watch`, que o serviço systemd `stoa-sift.service` passa a chamar. Ele compara o mtime das pastas a cada 5 s, como hoje, porque o inotify não funciona em montagens rclone. O rascunho de regra por IA continua, com a mesma prompt e a mesma validação.
   - **Footprint**: a visão "mapa do disco" (treemap) de qualquer pasta, alimentada pelo índice de tamanhos, mais "o que cresceu desde o último scan" e dicas de limpeza (node_modules, caches de apps, lixeira), com mover para a lixeira.
   - **Inspect**: a página "Stoa" nas propriedades, com o que o arquivo realmente é (assinatura mágica, histograma de bytes, primeira olhada) e checksums MD5, SHA-1, SHA-256 e BLAKE2b. Numa pasta, mostra o que a enche.
   - **Ask** (port do `stoa_ask`): os backends `claude` (CLI), `llama` (127.0.0.1:9931), `ollama` (127.0.0.1:11434) e `off`, configurados por `STOA_AI_BACKEND`/`STOA_AI_MODEL` (ambiente ou `~/.config/stoa/stoa.conf`). Mostra antes o que vai enviar, tem o filtro de segredos e só pergunta quando o botão é apertado.
   - **Compatibilidade**: lê e grava os mesmos arquivos de hoje: `~/.config/stoa/sift.json`, `~/.local/state/stoa/sift/journal.jsonl` e o histórico do Footprint em `~/.local/state/stoa/footprint/<sha256(path)[:16]>.json`. As regras e o histórico atuais continuam valendo, e trocar de versão não perde nada. Os testes do Sift Python (`tests/stoa_sift_test.py` no StoaLinux) viram a referência de comportamento para os testes Rust.
   - Fica de fora: `stoa-dfm` (gerenciador de dotfiles, não é ferramenta de arquivo). O widget de Drive da barra (`stoa-drive-status`) entra depois, no novo stoa-drive (ver Fase 2).
8. **Operações de arquivo**: copiar, mover, renomear, lixeira, apagar e criar pasta/arquivo, com fila de progresso, conflitos (substituir, pular, renomear, "para todos") e desfazer da última operação. Arrastar e soltar dentro do app e com outros apps (Wayland DnD), se o Slint permitir; ver Riscos.
9. **Paleta de comandos** (`Ctrl+K`): navegar para pasta, executar ação, trocar visão, ligar/desligar colunas e rodar regra do Sift.
10. (Renomear em lote agora é nativo; ver item 6.)
11. **Visual**: identidade Stoa (mármore, bronze, pergaminho, escuro; skill `stoa-brand-guidelines`) com um modo "fósforo" opcional, à moda do Phosphor: monoespaçado, brilho e scanline sutil. Funciona com teclado puro.
12. **Abrir com**: aplicativo padrão via xdg-mime/GIO, mais "Abrir com…" listando os `.desktop` compatíveis.

## Não-objetivos (v1)

- **Terminal acoplado**: fica para a fase 2. Na v1, `Ctrl+'` / "Abrir terminal aqui" abre o terminal disponível na pasta.
- Visão de duas colunas lado a lado (estilo Commander).
- Pré-visualização rica de arquivos (painel de preview). Na v1 tem só thumbnail na visão de ícones.
- Rede própria (SFTP/SMB). O que o gvfs monta aparece; o app não monta protocolos novos.
- Sincronização de config entre máquinas.
- Plugin system além de custom actions e colunas de comando.

## Anti-objetivos (seria fracasso mesmo funcionando)

- **Travar a UI** em pasta grande (100 mil itens), disco lento ou montagem de rede pendurada. Tudo que toca o disco roda fora da thread da UI.
- **Perder ou sobrescrever arquivo** sem confirmação. Operações destrutivas vão para a lixeira por padrão.
- **Índice de tamanhos que esquenta o notebook**: o scan roda com prioridade de I/O baixa (ioprio idle) e para com a bateria baixa.
- **Travar o sistema por causa do EGL da NVIDIA**: nunca rodar com o renderer padrão em desenvolvimento.
- Uma configuração de pasta que "vaza" para outra pasta sem o usuário pedir.

## Leveza (pedido de Vick: o mais leve e otimizado possível, rodando até em hardware velho)

Metas medidas num benchmark do repositório (`cargo bench`/example de medição), não só intenção:
- **Hardware de referência mínimo**: x86-64 sem extensões (sem `target-cpu=native`), 2 núcleos, 2 GB de RAM, sem GPU ou com GPU sem OpenGL moderno. Por isso o **renderer padrão é o de software do Slint** (`winit-software`), que já é o exigido em desenvolvimento por causa do EGL da NVIDIA. O renderer GL/Skia fica como opção.
- **Inicialização a frio** até a primeira lista desenhada: < 300 ms na máquina de desenvolvimento.
- **Memória ociosa** (uma janela, pasta com 1.000 itens): RSS < 60 MB. Com uma pasta de 100 mil itens: < 200 MB.
- **Binário release** < 25 MB, com LTO, `codegen-units = 1`, `strip` e `panic = "abort"` no perfil release.
- **CPU parada em repouso**: 0% sem animação nem timer acordando a CPU. Nada de polling: inotify e canais bloqueantes.
- Sem runtime async (tokio) nem WebView. Threads da std com canais. Dependências passam por crivo de peso: cada crate nova precisa justificar o tamanho e o tempo de build que traz.
- **Trabalho preguiçoso**: colunas caras, thumbnails e ferramentas só carregam quando usadas. O índice de tamanhos usa ioprio idle e no máximo uma thread de scan de fundo.
- O modo "fósforo" (brilho e scanline) é decorativo e barato: nada de blur nem sombra por frame. Pode ser desligado, e fica desligado por padrão se o renderer for o de software numa tela grande.

## Restrições

- Rust + Slint. Desenvolvimento e testes com `SLINT_BACKEND=winit-software` ou `headless`. Nunca `cargo run` puro.
- Wayland (niri). Sem dependência de X11.
- Licença e visibilidade: repositório público, como o linux-store. Sem dado pessoal em fixtures ou screenshots.
- Máquina: 16 GB de RAM, NVMe, HDs montados em `/mnt`. O índice deve caber em poucas dezenas de MB.
- Integra com o StoaLinux só por arquivos de config e estado compartilhados (ver item 7), pelo Kitty e por `tesseract`/`7z`/`unrar` quando presentes. Não chama scripts `stoa-*`.

## Abordagens consideradas

### Stack
- **Rust + Slint (escolhida por Vick).** É o mesmo padrão do linux-store, binário único e rápido.
- Python + GTK4 (proposta inicial) foi descartada: reaproveitaria o Sift direto, mas Vick escolheu Rust + Slint.

### Onde mora
- **Repo novo em `~/Development/stoa-files` (escolhido por Vick).** O StoaLinux só empacota e instala.
- Dentro do StoaLinux foi descartado: misturaria um workspace Cargo com scripts e dotfiles.

### Tamanho das pastas
1. **Índice próprio em segundo plano com cache e inotify (escolhido por Vick).** Funciona em qualquer pasta e mostra o valor na hora depois da primeira vez.
2. Calcular só as pastas visíveis, sem cache: simples, mas lento toda vez.
3. Ler só o cache do Footprint: o cache é raso e manual. Fica só como semente opcional.

### Integração com o Sift
- **Port nativo em Rust (decidido por Vick: tudo que já existe vira nativo).** Para não ter duas versões que divergem, o Python é aposentado: a versão Rust assume os mesmos arquivos, e o StoaLinux remove `stoa-sift`, `stoa-footprint`, `stoa-inspect.py` e a extensão do Thunar num PR depois da v1.
- Chamar a CLI `stoa-sift --json` (minha proposta anterior) foi descartado: mantinha Python no caminho e contrariava a leveza.

## Como funciona

### Arquitetura (espelha o linux-store)

Workspace Cargo:

- `core/` (`files-core`): modelo de entrada, provedores de coluna, config por pasta, parser de custom actions, índice de tamanhos. Não tem UI. É testável com diretórios temporários.
- `ops/` (`files-ops`): fila de operações de arquivo (copiar/mover/lixeira), conflitos e desfazer.
- `app/` (`files-app`): o `Engine`. Dono do estado, roda o trabalho lento em threads e se comunica com a UI por `Command`s e `Event`s.
- `gui/` (`stoa-files`): `.slint` e wiring. Examples headless geram PNGs para revisão.
- `cli/` (opcional): `stoa-files-index` para consultar e forçar o índice, útil em testes e depuração.

### Listagem
- Ler o diretório rende em lotes (por exemplo 500 entradas) para a lista aparecer antes de terminar.
- As colunas caras (dimensões, duração, git, colunas de comando) são calculadas só para as linhas visíveis, com cache por (path, mtime).
- O inotify na pasta aberta atualiza a lista.
- A lista é virtualizada. Atenção ao limite de ~32000 px do renderer de software, já visto no linux-store.

### Índice de tamanhos
- Armazenamento em SQLite (`rusqlite`) em `~/.local/state/stoa-files/sizes.db`. Cada linha guarda (dev, inode, path, total_bytes, item_count, dir_mtime, scanned_at). O tamanho é `st_blocks*512`, o mesmo critério do Footprint/du. Hardlinks contados uma vez por scan.
- Ao abrir uma pasta, as subpastas mostram o valor do índice na hora, marcado com "~" se pode estar desatualizado. Em paralelo, um scan com prioridade alta recalcula só aquelas subpastas e tira o "~".
- Fora isso, um scan de fundo com ioprio idle percorre `$HOME` sem cruzar filesystems. **Minha decisão**: montagens FUSE e de rede (`fuse.*`, inclusive `fuse.rclone` em `~/Drive/VGS`, nfs, cifs, sshfs, gvfs) ficam fora do scan de fundo para não disparar listagem ou download remoto. Os HDs em `/mnt` só entram no scan de fundo se forem adicionados nas configurações. Em qualquer pasta, inclusive essas, o tamanho é calculado sob demanda quando a pasta é aberta. No Drive, isso exige clique explícito em "calcular", porque listar o Drive pode custar caro.
- Invalidação: o inotify nas pastas abertas, mais a comparação do mtime da pasta ao reler. Uma mudança sobe a árvore marcando os ancestrais como "~".
- Pode usar o cache do Footprint como semente na primeira execução, se existir.

### Configuração por pasta
- O padrão global fica em `~/.config/stoa-files/config.toml`. As configurações por pasta ficam num store central (`~/.local/state/stoa-files/views.db`) com chave por path e por (dev, inode), para sobreviver a renomeação dentro do mesmo filesystem.
- "Aplicar às subpastas" (**minha decisão**): grava uma cópia única nas subpastas que já existem. Não cria herança viva, porque assim cada pasta fica fixa e uma mudança numa pasta-mãe não altera as filhas. Pastas novas usam o padrão global.
- Decidido com Vick: o que importa é que a visão de cada pasta fique fixa nela. O local de armazenamento é livre. Store central, sem arquivo oculto dentro das pastas, para não sujar repositórios git nem falhar em pastas só-leitura.

### Ferramentas e menu de contexto
- Cada ferramenta nativa é um módulo próprio: `tools/rename`, `tools/locksmith` (crate e binário separados por causa do pkexec e da CLI), `tools/archive`, `tools/image`, `tools/ocr` e `tools/drive`. A lógica fica sem UI e testável. As telas ficam em `gui/ui/tools/`.
- O menu de contexto agrupa: Abrir, Abrir com…, ações de arquivo, submenu "Ferramentas" (as nativas, filtradas pela seleção) e depois os comandos do usuário.
- Comandos do usuário: o comando passa pelo `sh -c` com os placeholders citados com shell-quote. A saída e os erros vão para um log visível. O processo não bloqueia a UI.
- O binário do Locksmith que roda via pkexec é somente leitura (sem `--kill` quando elevado), não aceita caminhos fora dos argumentos e é instalado com política polkit própria. Agentes nunca o executam com pkexec. Os testes usam processos filhos do próprio teste.

### Substituir o Thunar
- Depois que o stoa-files estiver estável, o StoaLinux retira o `uca.xml`, a extensão `thunar-stoa.c` e as versões Python de `stoa-sift`, `stoa-footprint` e `stoa-inspect.py` (o `stoa_ask` fica enquanto o kitten do Kitty usar). Isso fica num PR separado no StoaLinux, depois da v1. O Thunar continua instalado até lá. **Os scripts `yad` (`stoa-rename`, `stoa-locksmith`, `stoa-archive`, `stoa-resize`, `stoa-ocr`) ficam onde estão por enquanto** (decidido por Vick). Aposentá-los é uma decisão para depois.

### Sift, Footprint, Inspect
- `sift/` (crate `files-sift`): o modelo `Rule`, `plan()`, `run()`, `undo()`, `history()` e `watch()`, com lock de arquivo (`flock`) igual ao Python, para o vigia e a UI não moverem o mesmo arquivo ao mesmo tempo. Gera os binários `stoa-files-sift` (`list | preview [PASTA] | run | undo [ID] | watch`, mesma interface da CLI Python).
- O painel do Sift calcula `plan()` em thread ao entrar numa pasta que tem regra.
- O Footprint reaproveita o índice de tamanhos. O treemap é desenhado em Slint com retângulos simples (squarified), só até a profundidade visível. "O que cresceu" compara com o histórico em JSON.
- O Inspect lê só o necessário (cabeçalho e amostra para o histograma). Os checksums rodam em thread com progresso e podem ser cancelados.

## Fase 2 (fora da v1)
- **Widget do stoa-files na barra do Noctalia** (pedido de Vick, passo seguinte). O conteúdo será definido quando a fase começar. Candidatos: pastas recentes e favoritas, atividade do Sift, espaço em disco e estado dos drives. A arquitetura da v1 já deve permitir isso: o `Engine` e os índices expõem estado consultável por um processo externo (uma CLI `stoa-files status --json` ou um socket), sem abrir a janela.
- **Novo stoa-drive vindo do stoa-files** (pedido de Vick, passo seguinte). Substitui `stoa-drive.sh` e `stoa-drive-status`: remotes rclone, montar e desmontar, pin e unpin offline, uso do cache VFS e o status que hoje alimenta a pílula da barra. A v1 já traz a parte "offline / só na nuvem" e pin e unpin (item 6). O resto entra nessa fase, reaproveitando o mesmo módulo `tools/drive`.
- **Terminal acoplado, usando o terminal disponível** (decidido por Vick: nada de emulador próprio, nem `alacritty_terminal` nem outro). No Wayland um app não pode embutir a janela de outro (não existe XEmbed), então "embutido" vira acoplado:
  - O stoa-files abre o terminal disponível (mesma ordem da v1) e, no niri, usa o IPC (`niri msg`) para pô-lo na mesma coluna, abaixo da janela do gerenciador. Fechar ou esconder volta ao layout anterior.
  - Se o terminal for o Kitty, o diretório acompanha a pasta aberta via controle remoto (`kitty @ … cd`). Isso exige `allow_remote_control`/`listen_on`, que o StoaLinux já configura ou passa a configurar. Com outros terminais, o terminal abre na pasta atual, sem sincronizar depois.
  - Em compositores que não são o niri, o terminal abre como janela normal.
- Painel de preview.
- Locksmith: matar processo de outro usuário (elevado).

## Riscos
- **Drag-and-drop externo no Wayland**: confirmado no spike (`docs/spikes.md`) que nem o Slint 1.19 nem o winit 0.30 fazem drop entre apps no Wayland. Decidido por Vick: **implementar o drop de arquivo no Wayland por conta própria** (Fase 2): `wl_data_device` na mesma conexão da janela, `text/uri-list`, tanto entrando quanto saindo. Plano B: copiar/colar com `wl-copy`/`wl-paste`. Decidido por Vick (2026-12-21): o DnD é escrito como crate independente, fora do app e sem depender dele, com API pensada para ser proposta upstream (Slint ou winit); o stoa-files só a consome.
- **Menu de contexto e popups no Slint**: dá para fazer com `PopupWindow`, mas sem submenus nativos. Submenus serão componentes próprios.
- **Thumbnails**: gerar ou ler o cache freedesktop (`~/.cache/thumbnails`) em Rust.

## Fica com quem constrói
- Nomes de crates e módulos, esquema exato do SQLite, formato de `actions.toml`.
- Atalhos além de `Ctrl+K`, `Ctrl+'`, `Ctrl+T`/`Ctrl+W`, `Alt+←/→`, `Ctrl+L`, `F2`, `Delete`, `Ctrl+H`.
- A ordem das fases do plano, desde que o spike de DnD/popups venha cedo.

## Gerenciador padrão
- Decidido com Vick: **ainda não** na v1. O stoa-files não assume `inode/directory`, não implementa `org.freedesktop.FileManager1` e não faz automontagem. O Thunar continua cuidando disso até uma fase posterior. A arquitetura não deve impedir esses recursos depois (por exemplo, prever instância única com várias janelas).
