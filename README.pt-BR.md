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
  <a href="#instalação">Instalação</a>
  &nbsp;·&nbsp;
  <a href="docs/BENCHMARKS.md">Como medimos (em inglês)</a>
  &nbsp;·&nbsp;
  <a href="docs/qa.md">Checklist de QA (em espanhol)</a>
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

Ainda não há binários publicados. Compile a partir do código-fonte.

Requisitos: **macOS** e [Rust](https://rustup.rs) 1.90 ou superior. Pensado para macOS 15+ (o microfone usa o ScreenCaptureKit); testado apenas no **macOS 26.5 com Apple Silicon**.

```sh
git clone https://github.com/diegonella/grabalo && cd grabalo
cargo run --release -p grabalo
```

Para gerar um `Grabalo.app` com ícone: `scripts/bundle.sh`.

### Permissões

Na primeira vez o macOS vai pedir **Gravação de tela** e, se você ativar o microfone, **Microfone**. Se a gravação falhar com um erro de permissão, confira *Ajustes do Sistema → Privacidade e Segurança*. A permissão é atribuída ao app a partir do qual você executou o Grabalo (por exemplo, seu terminal).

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
