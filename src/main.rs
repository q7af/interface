use eframe::egui;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

// Configuração específica para Windows: oculta a janela de console preta ao rodar o app
#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[derive(Debug)]
enum MensagemDownload {
    Status(String),
    Concluido(bool, String),
}

// Estrutura para salvar as configurações do usuário em arquivo
#[derive(Serialize, Deserialize, Default)]
struct ConfigApp {
    modo_escuro: bool,
}

fn carregar_configuracao() -> ConfigApp {
    if let Some(mut caminho) = dirs::config_dir() {
        caminho.push("media_downloader_pro");
        fs::create_dir_all(&caminho).ok();
        caminho.push("config.json");
        
        if let Ok(conteudo) = fs::read_to_string(caminho) {
            if let Ok(config) = serde_json::from_str(&conteudo) {
                return config;
            }
        }
    }
    // Padrão caso não exista arquivo: Modo escuro ativado
    ConfigApp { modo_escuro: true }
}

fn salvar_configuracao(config: &ConfigApp) {
    if let Some(mut caminho) = dirs::config_dir() {
        caminho.push("media_downloader_pro");
        fs::create_dir_all(&caminho).ok();
        caminho.push("config.json");
        
        if let Ok(conteudo) = serde_json::to_string(config) {
            fs::write(caminho, conteudo).ok();
        }
    }
}

fn main() -> eframe::Result<()> {
    // Carrega a preferência salva ao iniciar
    let config_inicial = carregar_configuracao();
    let modo_escuro_salvo = config_inicial.modo_escuro;

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([500.0, 560.0])
            .with_resizable(false),
        ..Default::default()
    };

    eframe::run_native(
        "Media Downloader Pro",
        options,
        Box::new(move |cc| {
            // Aplica o tema salvo logo na inicialização
            if modo_escuro_salvo {
                cc.egui_ctx.set_visuals(egui::Visuals::dark());
            } else {
                cc.egui_ctx.set_visuals(egui::Visuals::light());
            }
            Ok(Box::new(DownloaderApp::new(modo_escuro_salvo)))
        }),
    )
}

struct DownloaderApp {
    url: String,
    formato_selecionado: usize,
    e_playlist: bool,
    pasta_destino: Option<PathBuf>,
    status_mensagem: String,
    em_progresso: bool,
    modo_escuro: bool,
    tx: Sender<MensagemDownload>,
    rx: Receiver<MensagemDownload>,
}

impl DownloaderApp {
    fn new(modo_escuro: bool) -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            url: String::new(),
            formato_selecionado: 2,
            e_playlist: false,
            pasta_destino: dirs::download_dir(),
            status_mensagem: String::from("Pronto para baixar (YouTube, SoundCloud & Spotify)."),
            em_progresso: false,
            modo_escuro,
            tx,
            rx,
        }
    }

    fn criar_comando(programa: &str) -> Command {
        let cmd = Command::new(programa);
        
        #[cfg(target_os = "windows")]
        {
            const CREATE_NO_WINDOW: u32 = 0x08000000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        
        cmd
    }

    fn iniciar_thread_download(&mut self) {
        self.em_progresso = true;
        self.status_mensagem = String::from("A iniciar download em background...");

        let url = self.url.clone();
        let formato = self.formato_selecionado;
        let playlist = self.e_playlist;
        let pasta_escolhida = self.pasta_destino.clone();
        let tx = self.tx.clone();

        thread::spawn(move || {
            let _ = tx.send(MensagemDownload::Status(String::from("A baixar... Por favor, aguarde.")));

            let e_spotify = url.contains("spotify.com");
            let programa = if e_spotify { "spotdl" } else { "yt-dlp" };

            let mut cmd = Self::criar_comando(programa);

            if let Some(pasta) = pasta_escolhida {
                if let Some(caminho_str) = pasta.to_str() {
                    if e_spotify {
                        let template = format!("{}/{{artist}} - {{title}}.{{output-ext}}", caminho_str);
                        cmd.arg("--output").arg(template);
                    } else {
                        let template = format!("{}/%(title)s.%(ext)s", caminho_str);
                        cmd.arg("-o").arg(template);
                    }
                }
            }

            if e_spotify {
                cmd.arg(&url);
            } else {
                if playlist {
                    cmd.arg("--yes-playlist");
                } else {
                    cmd.arg("--no-playlist");
                }

                cmd.arg("-N").arg("8");

                match formato {
                    1 => {
                        cmd.arg("-f").arg("bv*+ba/b").arg("--merge-output-format").arg("mkv");
                    }
                    2 => {
                        cmd.arg("-x")
                           .arg("--audio-format").arg("mp3")
                           .arg("--audio-quality").arg("0")
                           .arg("--embed-metadata")
                           .arg("--embed-thumbnail");
                    }
                    _ => {
                        cmd.arg("-f").arg("bv*[ext=mp4]+ba[ext=m4a]/b[ext=mp4] / bv*+ba/b")
                           .arg("--merge-output-format").arg("mp4")
                           .arg("--embed-metadata");
                    }
                }

                cmd.arg(url);
            }

            match cmd.status() {
                Ok(status) if status.success() => {
                    let _ = tx.send(MensagemDownload::Concluido(true, String::from("Sucesso! Mídia salva na pasta escolhida.")));
                }
                _ => {
                    let _ = tx.send(MensagemDownload::Concluido(false, String::from("Erro no download. Verifique se o yt-dlp/spotdl e o ffmpeg estão instalados.")));
                }
            }
        });
    }

    fn atualizar_ytdlp(&mut self) {
        self.status_mensagem = String::from("A verificar atualizações do yt-dlp...");
        let status = Self::criar_comando("yt-dlp").arg("-U").status();

        match status {
            Ok(s) if s.success() => {
                self.status_mensagem = String::from("yt-dlp e dependências atualizados!");
            }
            _ => {
                self.status_mensagem = String::from("Falha ao atualizar o yt-dlp.");
            }
        }
    }

    fn atualizar_ferramentas(&mut self) {
        self.atualizar_ytdlp();
    }
}

impl eframe::App for DownloaderApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                MensagemDownload::Status(texto) => {
                    self.status_mensagem = texto;
                }
                MensagemDownload::Concluido(_sucesso, texto) => {
                    self.status_mensagem = texto;
                    self.em_progresso = false;
                }
            }
        }

        if self.em_progresso {
            ctx.request_repaint();
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("🎵 Media Downloader Pro");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let icone_tema = if self.modo_escuro { "☀️ Modo Claro" } else { "🌙 Modo Escuro" };
                    if ui.button(icone_tema).clicked() {
                        self.modo_escuro = !self.modo_escuro;
                        if self.modo_escuro {
                            ctx.set_visuals(egui::Visuals::dark());
                        } else {
                            ctx.set_visuals(egui::Visuals::light());
                        }
                        // Salva imediatamente a preferência escolhida
                        salvar_configuracao(&ConfigApp {
                            modo_escuro: self.modo_escuro,
                        });
                    }
                });
            });

            ui.label("YouTube, SoundCloud & Spotify");
            ui.separator();
            ui.add_space(10.0);

            ui.label("URL do Vídeo, Música ou Playlist:");
            ui.add(
                egui::TextEdit::singleline(&mut self.url)
                    .hint_text("Cole o link do YouTube, SoundCloud ou Spotify..."),
            );
            ui.add_space(15.0);

            ui.label("Pasta de Destino:");
            ui.horizontal(|ui| {
                let texto_pasta = if let Some(ref caminho) = self.pasta_destino {
                    caminho.to_string_lossy().to_string()
                } else {
                    String::from("Nenhuma pasta selecionada")
                };

                ui.label(text_wrap_ellipses(&texto_pasta));

                if ui.button("📁 Escolher Pasta...").clicked() {
                    if let Some(caminho_escolhido) = rfd::FileDialog::new().pick_folder() {
                        self.pasta_destino = Some(caminho_escolhido);
                    }
                }
            });
            ui.add_space(15.0);

            ui.label("Formato de Saída:");
            ui.radio_value(&mut self.formato_selecionado, 0, "MP4 (Vídeo Alta Qualidade - YouTube)");
            ui.radio_value(&mut self.formato_selecionado, 1, "MKV (Múltiplas legendas/áudios)");
            ui.radio_value(&mut self.formato_selecionado, 2, "MP3 (Áudio + Metadados + Capa)");
            ui.add_space(15.0);

            ui.checkbox(&mut self.e_playlist, "Baixar Playlist / Perfil Completo");
            ui.add_space(20.0);

            ui.horizontal(|ui| {
                let btn_texto = if self.em_progresso { "Baixando..." } else { "📥 Iniciar Download" };
                if ui.add_enabled(!self.em_progresso, egui::Button::new(btn_texto)).clicked() {
                    if self.url.trim().is_empty() {
                        self.status_mensagem = String::from("Erro: A URL não pode estar vazia!");
                    } else if self.pasta_destino.is_none() {
                        self.status_mensagem = String::from("Erro: Selecione uma pasta de destino!");
                    } else {
                        self.iniciar_thread_download();
                    }
                }

                if ui.button("🔄 Atualizar Ferramentas").clicked() {
                    self.atualizar_ferramentas();
                }
            });

            ui.add_space(20.0);
            ui.separator();
            ui.add_space(10.0);

            ui.label("Status:");
            ui.colored_label(
                if self.em_progresso { 
                    egui::Color32::YELLOW 
                } else if self.status_mensagem.starts_with("Erro") || self.status_mensagem.starts_with("Aviso") {
                    egui::Color32::LIGHT_RED
                } else { 
                    egui::Color32::LIGHT_GREEN 
                },
                &self.status_mensagem,
            );
        });
    }
}

fn text_wrap_ellipses(text: &str) -> String {
    if text.len() > 35 {
        format!("...{}", &text[text.len() - 32..])
    } else {
        text.to_string()
    }
}
