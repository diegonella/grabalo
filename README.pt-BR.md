<p align="center">
  <img src="docs/icon.png" width="128" height="128" alt="Ícone do Grabalo">
</p>

<h1 align="center">Grabalo</h1>

<p align="center">
  <b>Gravador de tela nativo para macOS, escrito em Rust.</b><br>
  Leve, sem Electron, sem ffmpeg. Tela, janela ou área, com áudio do sistema e microfone.
</p>

<p align="center">
  <a href="README.md">English</a> · <a href="README.es.md">Español</a> · <b>Português</b>
</p>

<p align="center">
  <a href="https://github.com/diegonella/grabalo/releases/latest"><b>Baixar para macOS</b></a>
  &nbsp;·&nbsp;
  <a href="#instalação">Instalação</a>
  &nbsp;·&nbsp;
  <a href="docs/BENCHMARKS.md">Como medimos (em inglês)</a>
  &nbsp;·&nbsp;
  <a href="docs/qa.md">Checklist de QA (em espanhol)</a>
</p>

<p align="center">
  <img src="docs/screenshot.pt-BR.png" width="320" alt="Janela do Grabalo: modo de captura, áudio, webcam, atraso e o botão Gravar">
</p>

> [!NOTE]
> O Grabalo está em desenvolvimento inicial. O que está em **Funções** existe hoje; o que está no **Roteiro** ainda não. O aviso de interrupção automática e os atalhos configuráveis têm testes de lógica, mas pouco teste manual: se algo falhar, abra uma issue.

## Funções

- **Três modos de captura**: tela inteira, uma **janela** específica ou uma **área** que você desenha com o mouse (com um botão *Gravar* visível; Enter ou duplo clique também funcionam).
- **Áudio**: do sistema e microfone, em faixas separadas no mesmo arquivo.
- **Pausa e retomada** reais: o vídeo não fica com buraco, o trecho pausado é cortado.
- **Contagem regressiva** opcional (3, 5 ou 10 s).
- **Atalhos globais** configuráveis que funcionam com qualquer app em primeiro plano (por padrão `Ctrl+Opt+R` grava/para e `Ctrl+Opt+P` pausa).
- **Barra de menus**: ícone na barra com gravar, pausar, parar e abrir pasta.
- **Webcam sobre o vídeo** (picture-in-picture): círculo ou quadrado, em qualquer canto e com tamanho ajustável. A câmera só liga enquanto você grava, e uma pré-visualização flutuante opcional deixa você ver como está aparecendo.
- **Seletor de microfone**: o integrado, fones de ouvido, USB ou Bluetooth. Um interruptor liga ou desliga todo o áudio.
- **Não atrapalha**: a janela pode se ocultar durante a gravação, deixando uma barra flutuante (cronômetro, pausa, parar) que você arrasta para onde quiser.
- **Avisa o que falta**: se uma permissão estiver negada, explica como resolver em vez de falhar em silêncio.
- **Ao terminar**: mostra o arquivo no Finder ou abre a página de envio do YouTube pronta para arrastá-lo.
- **Três idiomas**: espanhol, inglês e português. Segue o idioma do sistema e, se não o tiver, usa inglês; dá para mudar em Ajustes.
- **Formatos**: H.264 ou HEVC, MP4 ou MOV, a 24, 30 ou 60 fps. Codifica com `AVAssetWriter`, que usa o encoder da Apple (por hardware quando o sistema permite).
- **Não grava a si mesmo**: o painel e o seletor de área ficam fora do vídeo.
- **Avisa se a gravação parar sozinha** (por exemplo, se você fechar a janela que está gravando) e mantém o que foi gravado até ali.
- **Ajustes** que são lembrados: pasta de destino, qualidade, cursor, atalhos. Se o arquivo se corromper, inicia com os valores padrão e guarda uma cópia.

## Leve por design

Grabalo contra o **Movavi Screen Recorder** 24.8.3, gravando a tela inteira com áudio do sistema:

|                      | Grabalo        | Movavi          | Grabalo usa |
| -------------------- | -------------- | --------------- | ----------- |
| CPU (um núcleo)      | **5,1 %**      | 19,7 %          | 74% menos   |
| Memória              | **62 MB**      | 163 MB          | 62% menos   |
| Resolução gravada    | 3024 × 1964    | ≈ 1512 × 982    | 4× pixels   |

<sub>Apple M5, macOS 26.5. Média de 3 execuções de 15 s cada (CPU com `ps`, 100% = um núcleo; Grabalo 4,8–5,4%, Movavi 19,5–19,8%). Grabalo: build release, H.264 a 30 fps, resolução Retina nativa. Movavi: 25 fps, *Scale down Retina* e *SuperSpeed* ativados.</sub>

**Leia isto antes de citar os números.** São honestos, mas têm limites:

- **Cena quase estática.** O ScreenCaptureKit só entrega frames quando a tela muda; no teste, o Grabalo escreveu ~13 fps efetivos. Com conteúdo em movimento constante (um vídeo, uma animação) a CPU do Grabalo sobe. Ainda não medimos esse caso.
- **Um só equipamento e uma só cena.** Com outro hardware ou conteúdo os resultados vão variar.
- **O Movavi variou entre medições**: uma execução anterior, com outra atividade na tela, deu 32% de CPU e 355 MB. Usamos as três execuções estáveis, que são as mais favoráveis ao Movavi.
- Medições feitas com o script [`scripts/bench.sh`](scripts/bench.sh). Os dados brutos e como repeti-las estão em [docs/BENCHMARKS.md](docs/BENCHMARKS.md) (em inglês). Se seus resultados forem diferentes, abra uma issue.

## Instalação

**Você precisa de:** um Mac com **macOS 15 ou superior** e **Apple Silicon**. Foi testado apenas no **macOS 26.5**.

Com o [Homebrew](https://brew.sh):

```sh
brew install --cask diegonella/tap/grabalo
```

Ou manualmente:

1. Baixe `Grabalo-…-macos-arm64.zip` em [Releases](https://github.com/diegonella/grabalo/releases/latest).
2. Descompacte e mova o **Grabalo** para Aplicativos.
3. Abra. O app é assinado e notarizado pela Apple, então o macOS o abre sem avisos.

O Grabalo é um **app da barra de menus**: não tem ícone no Dock. Procure o pontinho na barra de menus; o menu tem *Mostrar o Grabalo*, *Gravar tela*, *Pausar* e *Parar*. O atalho padrão para começar e parar é `Ctrl+Opt+R`.

### Compilar a partir do código

Não é preciso para usar o Grabalo. É para desenvolvedores e leva alguns minutos. Não é preciso saber Rust.

1. **Instale as ferramentas de linha de comando da Apple** (compilador e linker). Uma janela vai pedir confirmação:

   ```sh
   xcode-select --install
   ```

2. **Instale o Rust** (1.90 ou superior) e depois **feche e abra o terminal de novo**:

   ```sh
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
   ```

3. **Baixe e compile o app.** A primeira compilação constrói todas as dependências e pode demorar vários minutos:

   ```sh
   git clone https://github.com/diegonella/grabalo
   cd grabalo
   scripts/bundle.sh
   ```

   Ao final mostra o caminho do app pronto, `target/grabalo.app`. Pode aparecer um aviso sobre a assinatura; ele é explicado [mais abaixo](#assinatura-e-permissões-que-voltam-a-ser-pedidas).

4. **Abra-o** (se quiser, copie antes para Aplicativos):

   ```sh
   cp -R target/grabalo.app /Applications/    # opcional
   open target/grabalo.app
   ```

Prefere não montar o `.app`? `cargo run --release -p grabalo` também funciona, mas o macOS concede as permissões ao seu terminal e não ao Grabalo.

### Permissões

- **Gravação de tela** é obrigatória. Se faltar, o app avisa e mostra um botão que abre *Ajustes do Sistema → Privacidade e Segurança → Gravação de Tela*. Ative o **Grabalo** ali e **abra o app de novo**: o macOS só aplica essa permissão aos apps que iniciam depois.
- **Microfone** e **Câmera** são pedidos na primeira vez que você os usa. Se negar algum, o Grabalo avisa e continua funcionando sem ele.

### Assinatura e permissões que voltam a ser pedidas

Esta seção só vale se você compila a partir do código: a versão que você baixa já é assinada e notarizada pela Apple.

O `scripts/bundle.sh` assina o app com um certificado chamado `grabalo-dev`. Se ele não existir no seu Mac, assina *ad-hoc* e mostra um aviso. Funciona, mas o macOS trata cada recompilação como um app diferente e **pede de novo a permissão de Gravação de tela a cada vez**. Se você compila uma vez só, ignore isto. Se recompila com frequência, crie o certificado uma vez: *Acesso às Chaves → Assistente de Certificados → Criar um Certificado…*, com o nome `grabalo-dev` e o tipo **Assinatura de Código**; o script o usa sozinho a partir daí.

### Onde ficam as coisas e como desinstalar

- As gravações vão para `~/Movies/grabalo`, a menos que você escolha outra pasta em Ajustes.
- Os ajustes ficam em `~/Library/Application Support/dev.grabalo.grabalo/`.
- Para desinstalar, execute `brew uninstall --cask grabalo` (ou apague `Grabalo.app`) e apague essa pasta de ajustes. Suas gravações não são tocadas.

### Se gravar não faz nada

Primeiro confira se o **Grabalo** está ativado em *Ajustes do Sistema → Privacidade e Segurança → Gravação de Tela* e abra o app de novo. Se estiver ativado e continuar sem fazer nada, reinicie a permissão e conceda de novo:

```sh
tccutil reset ScreenCapture dev.grabalo.app
```

Há também uma ferramenta de linha de comando para diagnosticar e gravar sem interface:

```sh
cargo run -p grabalo-cli -- doctor --request   # estado das permissões
cargo run -p grabalo-cli -- windows            # janelas disponíveis
cargo run -p grabalo-cli -- record --out prueba.mp4 --duration 5 --system-audio
```

## Arquitetura

Workspace do Cargo com arquitetura hexagonal:

| Crate | Responsabilidade |
| --- | --- |
| `grabalo-core` | Domínio puro, sem macOS: máquina de estados da sessão, relógio de pausa, ajustes e portas. |
| `grabalo-macos` | Adaptadores: ScreenCaptureKit, `AVAssetWriter`, permissões TCC. |
| `grabalo-cli` | Ferramenta de linha de comando sobre o motor. |
| `grabalo` | App de barra de menus com egui. |

O pipeline é `SCStream → CMSampleBuffer → AVAssetWriter` próprio (não `SCRecordingOutput`), porque é preciso controlar os timestamps para poder pausar.

## Roteiro

Pendente, nesta ordem aproximada: desenho sobre a tela, capturas de tela e captura com rolagem, agendador de gravações, editor de corte e exportação (GIF, M4A).

## Agradecimentos e esclarecimentos

O Grabalo é um projeto **independente**. Não tem relação, afiliação nem aval da Movavi, e não compartilha código, ícones nem recursos com nenhum outro produto. *Movavi* e *Movavi Screen Recorder* são marcas de seus respectivos donos e são mencionadas apenas para descrever com o que foi feita a comparação de consumo.

As funções do Grabalo se inspiram no que fazem gravadores de tela como esse, e o formato deste README, no do [Midulive](https://github.com/midudev/midulive).

## Licença

[GNU GPL v3](LICENSE). Se você distribuir uma versão modificada, ela precisa continuar sendo software livre sob a mesma licença.
