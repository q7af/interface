use eframe::egui;
use std::process::Command;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

// Mensagens que a thread de download pode enviar para a interface
#[derive(Debug)]
enum MensagemDownload {
    Status(String),
    Concluido(bool, String),
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([450.0, 480.0])
            .with_resizable(false),
        ..Default::default()
    };

    eframe::run_native(
        "YouTube Downloader Pro",
        options,
        Box::new(|_cc| Ok(Box::new(DownloaderApp::default()))),
    )
}

struct DownloaderApp {
    url: String,
    formato_selecionado: usize, // 0: MP4, 1: MKV, 2: MP3
    e_playlist: bool,
    status_mensagem: String,
    em_progresso: bool,
    tx: Sender<MensagemDownload>,
    rx: Receiver<MensagemDownload>,
}

impl Default for DownloaderApp {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            url: String::new(),
            formato_selecionado: 0,
            e_playlist: false,
            status_mensagem: String::from("Pronto para baixar."),
            em_progresso: false,
            tx,
            rx,
        }
    }
}

impl eframe::App for DownloaderApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // 1. Verifica mensagens da thread de download em segundo plano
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

        // 2. Mantém a interface fluida redesenhando enquanto o download ocorre
        if self.em_progresso {
            ctx.request_repaint();
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.add_space(10.0);
            ui.heading("🎬 YouTube Downloader Pro");
            ui.separator();
            ui.add_space(10.0);

            // Campo de URL
            ui.label("URL do Vídeo ou Playlist:");
            ui.add(
                egui::TextEdit::singleline(&mut self.url)
                    .hint_text("Cole o link do YouTube aqui..."),
            );
            ui.add_space(15.0);

            // Seleção de Formato
            ui.label("Formato de Saída:");
            ui.radio_value(&mut self.formato_selecionado, 0, "MP4 (Vídeo Alta Qualidade)");
            ui.radio_value(&mut self.formato_selecionado, 1, "MKV (Múltiplas legendas/áudios)");
            ui.radio_value(&mut self.formato_selecionado, 2, "MP3 (Apenas Áudio)");
            ui.add_space(15.0);

            // Checkbox para Playlist
            ui.checkbox(&mut self.e_playlist, "Baixar Playlist Completa");
            ui.add_space(20.0);

            // Botões de Ação
            ui.horizontal(|ui| {
                let btn_texto = if self.em_progresso { "Baixando..." } else { "📥 Iniciar Download" };
                if ui.add_enabled(!self.em_progresso, egui::Button::new(btn_texto)).clicked() {
                    if self.url.trim().is_empty() {
                        self.status_mensagem = String::from("Erro: A URL não pode estar vazia!");
                    } else {
                        self.iniciar_thread_download();
                    }
                }

                if ui.button("🔄 Atualizar yt-dlp").clicked() {
                    self.atualizar_ytdlp();
                }
            });

            ui.add_space(20.0);
            ui.separator();
            ui.add_space(10.0);

            // Caixa de Status
            ui.label("Status:");
            ui.colored_label(
                if self.em_progresso { egui::Color32::YELLOW } else { egui::Color32::LIGHT_GREEN },
                &self.status_mensagem,
            );
        });
    }
}

impl DownloaderApp {
    fn iniciar_thread_download(&mut self) {
        self.em_progresso = true;
        self.status_mensagem = String::from("A iniciar download em background...");

        let url = self.url.clone();
        let formato = self.formato_selecionado;
        let playlist = self.e_playlist;
        let tx = self.tx.clone();

        // Executa em thread separada para não congelar a interface gráfica
        thread::spawn(move || {
            let _ = tx.send(MensagemDownload::Status(String::from("A baixar... Por favor, aguarde.")));

            let mut cmd = Command::new("yt-dlp");

            if let Some(pasta_downloads) = dirs::download_dir() {
                if let Some(caminho_str) = pasta_downloads.to_str() {
                    let template = format!("{}/%(title)s.%(ext)s", caminho_str);
                    cmd.arg("-o").arg(template);
                }
            } else {
                cmd.arg("-o").arg("%(title)s.%(ext)s");
            }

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
                       .arg("--embed-thumbnail")
                       .arg("--parse-metadata").arg("nothing:%(meta_track)s");
                }
                _ => {
                    cmd.arg("-f").arg("bv*[ext=mp4]+ba[ext=m4a]/b[ext=mp4] / bv*+ba/b")
                       .arg("--merge-output-format").arg("mp4");
                }
            }

            cmd.arg(url);

            match cmd.status() {
                Ok(status) if status.success() => {
                    let _ = tx.send(MensagemDownload::Concluido(true, String::from("Sucesso! Salvo na pasta Downloads.")));
                }
                _ => {
                    let _ = tx.send(MensagemDownload::Concluido(false, String::from("Erro no download. Verifique o ffmpeg e a URL.")));
                }
            }
        });
    }

    fn atualizar_ytdlp(&mut self) {
        self.status_mensagem = String::from("A verificar atualizações do yt-dlp...");
        let status = Command::new("yt-dlp").arg("-U").status();

        match status {
            Ok(s) if s.success() => {
                self.status_mensagem = String::from("yt-dlp atualizado com sucesso!");
            }
            _ => {
                self.status_mensagem = String::from("Falha ao atualizar o yt-dlp.");
            }
        }
    }
}
