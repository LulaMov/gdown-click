import type { JobStatus, Lang } from "../types";

export interface Messages {
  filters: {
    all: string;
    active: string;
    done: string;
    error: string;
  };
  gdownReady: (ver: string) => string;
  gdownMissing: string;
  settings: string;
  searchPlaceholder: string;
  clearFinished: string;
  pasteLink: string;
  newDownload: string;
  emptyTitle: string;
  emptySubtitle: string;
  emptyFiltered: string;
  status: Record<JobStatus, string>;
  phaseLabels: Record<string, string>;
  filesCount: (done: number, total: number | null) => string;
  sizes: {
    downloaded: string;
    total: string;
    remaining: string;
  };
  privateTag: string;
  attemptTag: (attempt: number, tries: number) => string;
  actions: {
    pause: string;
    resume: string;
    restart: string;
    reveal: string;
    log: string;
    cancel: string;
    remove: string;
    copyLink: string;
  };
  newSheet: {
    title: string;
    subtitle: string;
    linksLabel: string;
    linksPlaceholder: string;
    destLabel: string;
    choose: string;
    recentLabel: string;
    privateFolder: string;
    useCookiesFrom: string;
    browserOther: string;
    privateHint: string;
    cancel: string;
    submit: string;
  };
  extSheet: {
    title: string;
    subtitle: string;
    folderKind: string;
    fileKind: string;
    cookiesAttached: (n: number) => string;
    destLabel: string;
    choose: string;
    ignore: string;
    download: string;
  };
  logSheet: {
    title: string;
    copy: string;
    copied: string;
    close: string;
    empty: string;
  };
  unifiedLog: {
    showLog: string;
    hideLog: string;
    allProcesses: string;
    copy: string;
    copied: string;
    clear: string;
    empty: string;
    followTail: string;
  };
  settingsModal: {
    title: string;
    tabs: {
      general: string;
      downloads: string;
      advanced: string;
      permissions: string;
    };
    defaultDest: string;
    choose: string;
    language: string;
    langEn: string;
    langPt: string;
    focusOnRequest: string;
    focusHint: string;
    autoResume: string;
    autoResumeHint: string;
    tries: string;
    waitSecs: string;
    timeoutSecs: string;
    defaultBrowser: string;
    notificationsOn: string;
    notificationsHint: string;
    gdownPath: string;
    gdownAutoPlaceholder: string;
    gdownDetected: (path: string, ver: string) => string;
    port: string;
    portHint: string;
    cancel: string;
    save: string;
  };
  permissions: {
    general: string;
    intro: string;
    browserAccess: string;
    fullDiskAccess: string;
    appDataAccess: string;
    statusGranted: string;
    statusDenied: string;
    statusUnknown: string;
    statusNotApplicable: string;
    statusNotInstalled: string;
    openFullDisk: string;
    openAppData: string;
    openFiles: string;
    openNotificationSettings: string;
    revealApp: string;
    refresh: string;
    hint: string;
    extensionHint: string;
    cookiesTitle: string;
    notificationsTitle: string;
    notificationsGranted: string;
    notificationsDenied: string;
    notificationsNotDetermined: string;
    notificationsNeedsBundle: string;
    requestNotifications: string;
    sendTest: string;
    testSent: string;
    testCookies: string;
    testRunning: string;
    testOk: (browser: string, count: number) => string;
    testFailed: (browser: string, detail: string) => string;
    profile: (name: string) => string;
    browserReadable: (profile: string | null) => string;
  };
  onboarding: {
    title: string;
    subtitle: string;
    notificationsBody: string;
    cookiesBody: string;
    allowNotifications: string;
    openFullDisk: string;
    revealApp: string;
    skip: string;
    done: string;
    laterHint: string;
  };
  setup: {
    title: string;
    subtitle: string;
    logLabel: string;
    retry: string;
    errorHint: string;
    warnings: string;
    repair: string;
    repairing: string;
    repairHint: string;
    phases: Record<string, string>;
  };
  toasts: {
    queued: (n: number) => string;
    alreadyActive: string;
    cleared: (n: number) => string;
    clipboardEmpty: string;
    clipboardNoDriveLink: string;
    linkCopied: string;
    settingsSaved: string;
    requestAccepted: string;
  };
}

const en: Messages = {
  filters: {
    all: "All Downloads",
    active: "Active",
    done: "Completed",
    error: "Failed",
  },
  gdownReady: (ver) => `gdown ${ver}`,
  gdownMissing: "gdown not found",
  settings: "Settings…",
  searchPlaceholder: "Search",
  clearFinished: "Clear",
  pasteLink: "Paste Link",
  newDownload: "New",
  emptyTitle: "No downloads yet",
  emptySubtitle:
    "Paste a Google Drive link (⌘V), click New (⌘N), or send a private folder from the browser extension.",
  emptyFiltered: "No downloads match this filter.",
  status: {
    queued: "Queued",
    running: "Downloading",
    paused: "Paused",
    waiting: "Reconnecting",
    done: "Completed",
    error: "Error",
    canceled: "Canceled",
    interrupted: "Interrupted",
  },
  phaseLabels: {
    "na fila": "Queued",
    "conectando ao Drive": "Connecting to Drive",
    "listando arquivos": "Listing files",
    "montando estrutura de pastas": "Building folder tree",
    "iniciando gdown": "Starting gdown",
    finalizando: "Finishing",
    "concluído": "Completed",
    pausado: "Paused",
    "pausado (app reaberto)": "Paused (reopened)",
    retomando: "Resuming",
    "retomando automaticamente": "Auto-resuming",
    reiniciando: "Restarting",
    cancelado: "Canceled",
    "app foi fechado durante o download": "App closed during download",
    "acompanhando processo que ficou rodando": "Re-adopted running process",
    "o Drive não devolveu a lista de arquivos": "Drive returned empty file list",
    "o gdown terminou sem o app acompanhar": "gdown exited while app was closed",
    "acesso negado pelo Drive (403)": "Access denied by Drive (403)",
    "não encontrado no Drive (404)": "Not found on Drive (404)",
    "sem acesso aos cookies do navegador": "Browser cookies blocked by macOS",
  },
  filesCount: (done, total) =>
    total != null ? `${done}/${total} files` : `${done} files`,
  sizes: {
    downloaded: "Downloaded",
    total: "Size",
    remaining: "Remaining",
  },
  privateTag: "Private",
  attemptTag: (a, t) => `Attempt ${a}/${t}`,
  actions: {
    pause: "Pause",
    resume: "Resume",
    restart: "Restart",
    reveal: "Reveal in Finder",
    log: "View Log",
    cancel: "Cancel",
    remove: "Remove",
    copyLink: "Copy Link",
  },
  newSheet: {
    title: "New Download",
    subtitle: "Paste one or more Google Drive folder or file links.",
    linksLabel: "Drive links",
    linksPlaceholder: "https://drive.google.com/drive/folders/...",
    destLabel: "Save to",
    choose: "Choose…",
    recentLabel: "Recent",
    privateFolder: "Private folder (requires cookies)",
    useCookiesFrom: "Cookies from",
    browserOther: "Saved (_shared.txt)",
    privateHint:
      "Tip: for private folders, clicking the gdown-click extension in your browser sends fresh session cookies automatically.",
    cancel: "Cancel",
    submit: "Download",
  },
  extSheet: {
    title: "Link Received from Browser",
    subtitle: "Choose where to save this Google Drive download.",
    folderKind: "Folder",
    fileKind: "File",
    cookiesAttached: (n) => `${n} session cookies attached`,
    destLabel: "Destination folder",
    choose: "Choose…",
    ignore: "Ignore",
    download: "Download",
  },
  logSheet: {
    title: "Download Log",
    copy: "Copy",
    copied: "Copied",
    close: "Close",
    empty: "(no log output yet)",
  },
  unifiedLog: {
    showLog: "Show Log",
    hideLog: "Hide Log",
    allProcesses: "All processes",
    copy: "Copy",
    copied: "Copied",
    clear: "Clear",
    empty: "Waiting for process activity…",
    followTail: "Jump to bottom",
  },
  settingsModal: {
    title: "Settings",
    tabs: {
      general: "General",
      downloads: "Downloads",
      permissions: "Permissions",
      advanced: "Advanced",
    },
    defaultDest: "Default destination folder",
    choose: "Choose…",
    language: "Language",
    langEn: "English",
    langPt: "Português (Brasil)",
    focusOnRequest: "Bring window to front on browser link",
    focusHint: "Activates the app when the browser extension sends a folder.",
    autoResume: "Resume interrupted downloads on launch",
    autoResumeHint: "Automatically re-queues downloads if gdown stopped while closed.",
    tries: "Max retry attempts",
    waitSecs: "Retry wait (seconds)",
    timeoutSecs: "Connection timeout (seconds)",
    defaultBrowser: "Default cookies browser",
    notificationsOn: "Notify when a download finishes or fails",
    notificationsHint: "Uses macOS notifications; manage the permission in the Permissions tab.",
    gdownPath: "Custom gdown executable path",
    gdownAutoPlaceholder: "Auto-detect (~/.local/share/gdown-click/venv/bin/gdown)",
    gdownDetected: (path, ver) => `Detected: ${path} (v${ver})`,
    port: "Local extension bridge port",
    portHint: "Requires restarting the app to bind a new port.",
    cancel: "Cancel",
    save: "Save",
  },
  permissions: {
    general: "macOS privacy",
    intro:
      "To download with your Google session, the app reads the cookie database of the browser you picked. macOS blocks that until you allow it.",
    browserAccess: "Browser data access",
    fullDiskAccess: "Full Disk Access",
    appDataAccess: "Data from other apps",
    statusGranted: "Granted",
    statusDenied: "Blocked by macOS",
    statusUnknown: "Not detected",
    statusNotApplicable: "Not applicable",
    statusNotInstalled: "Browser not installed",
    openFullDisk: "Open Full Disk Access…",
    openAppData: "Open App Data settings…",
    openFiles: "Open Files & Folders…",
    openNotificationSettings: "Open Notification settings…",
    revealApp: "Show app in Finder",
    refresh: "Check again",
    hint:
      "Drag gdown-click.app into the Full Disk Access list, then reopen the app. If macOS shows the “access data from other apps” dialog, choose Allow.",
    extensionHint:
      "No permission at all? Click the gdown-click button in Brave/Chrome — the extension sends fresh session cookies, so private folders download without Full Disk Access.",
    cookiesTitle: "Cookies database",
    notificationsTitle: "Notifications",
    notificationsGranted: "Allowed",
    notificationsDenied: "Denied — enable it in System Settings",
    notificationsNotDetermined: "Not requested yet",
    notificationsNeedsBundle: "Only available in the built .app (tauri dev has no bundle id)",
    requestNotifications: "Request permission",
    sendTest: "Send test notification",
    testSent: "Test notification sent",
    testCookies: "Test cookies",
    testRunning: "Reading cookies…",
    testOk: (browser, count) => `${browser}: ${count} Google cookies imported`,
    testFailed: (browser, detail) => `${browser} failed — ${detail}`,
    profile: (name) => `profile ${name}`,
    browserReadable: (profile) =>
      profile ? `Cookies database readable (${profile})` : "Cookies database readable",
  },
  onboarding: {
    title: "Welcome to gdown-click",
    subtitle:
      "Two permissions make downloads with your Google account work. You can change them later in Settings → Permissions.",
    notificationsBody: "Get a banner when a download finishes or fails.",
    cookiesBody:
      "To read your browser's Drive session for private folders, macOS needs to allow access to the browser data.",
    allowNotifications: "Allow notifications",
    openFullDisk: "Full Disk Access…",
    revealApp: "Show app in Finder",
    skip: "Not now",
    done: "Start using",
    laterHint: "You can run this setup again from Settings → Permissions.",
  },
  setup: {
    title: "Preparing gdown",
    subtitle:
      "First run only: the app creates its own Python environment from the runtime bundled inside the app. No separate script needed.",
    logLabel: "Details",
    retry: "Try again",
    errorHint: "The environment could not be prepared. Check the details below and try again.",
    warnings: "Warnings",
    repair: "Reinstall gdown",
    repairing: "Reinstalling…",
    repairHint: "Recreates the isolated Python environment used by the app.",
    phases: {
      checking: "Checking the environment",
      "creating-venv": "Creating the Python environment",
      installing: "Installing gdown",
      verifying: "Verifying the installation",
      registering: "Registering the browser host",
      done: "Ready",
      error: "Something went wrong",
    },
  },
  toasts: {
    queued: (n) => (n === 1 ? "Download queued" : `${n} downloads queued`),
    alreadyActive: "This link is already in the active queue",
    cleared: (n) => `Cleared ${n} finished job(s)`,
    clipboardEmpty: "Clipboard is empty",
    clipboardNoDriveLink: "No Google Drive link found on clipboard",
    linkCopied: "Link copied to clipboard",
    settingsSaved: "Settings saved",
    requestAccepted: "Download started from browser link",
  },
};

const pt: Messages = {
  filters: {
    all: "Todos",
    active: "Em andamento",
    done: "Concluídos",
    error: "Com erro",
  },
  gdownReady: (ver) => `gdown ${ver}`,
  gdownMissing: "gdown não encontrado",
  settings: "Ajustes…",
  searchPlaceholder: "Buscar",
  clearFinished: "Limpar",
  pasteLink: "Colar Link",
  newDownload: "Novo",
  emptyTitle: "Nenhum download ainda",
  emptySubtitle:
    "Cole um link do Google Drive (⌘V), clique em Novo (⌘N) ou envie uma pasta privada pela extensão do navegador.",
  emptyFiltered: "Nenhum download neste filtro.",
  status: {
    queued: "Na fila",
    running: "Baixando",
    paused: "Pausado",
    waiting: "Reconectando",
    done: "Concluído",
    error: "Erro",
    canceled: "Cancelado",
    interrupted: "Interrompido",
  },
  phaseLabels: {
    "na fila": "Na fila",
    "conectando ao Drive": "Conectando ao Drive",
    "listando arquivos": "Listando arquivos",
    "montando estrutura de pastas": "Montando estrutura de pastas",
    "iniciando gdown": "Iniciando gdown",
    finalizando: "Finalizando",
    "concluído": "Concluído",
    pausado: "Pausado",
    "pausado (app reaberto)": "Pausado (reaberto)",
    retomando: "Retomando",
    "retomando automaticamente": "Retomando automaticamente",
    reiniciando: "Reiniciando",
    cancelado: "Cancelado",
    "app foi fechado durante o download": "App fechado durante o download",
    "acompanhando processo que ficou rodando": "Acompanhando processo em execução",
    "o Drive não devolveu a lista de arquivos": "O Drive retornou listagem vazia",
    "o gdown terminou sem o app acompanhar": "gdown encerrou com o app fechado",
    "acesso negado pelo Drive (403)": "Acesso negado pelo Drive (403)",
    "não encontrado no Drive (404)": "Não encontrado no Drive (404)",
    "sem acesso aos cookies do navegador": "Sem acesso aos cookies do navegador",
  },
  filesCount: (done, total) =>
    total != null ? `${done}/${total} arquivos` : `${done} arquivos`,
  sizes: {
    downloaded: "Baixado",
    total: "Tamanho",
    remaining: "Falta",
  },
  privateTag: "Privada",
  attemptTag: (a, t) => `Tentativa ${a}/${t}`,
  actions: {
    pause: "Pausar",
    resume: "Retomar",
    restart: "Reiniciar",
    reveal: "Mostrar no Finder",
    log: "Ver Log",
    cancel: "Cancelar",
    remove: "Remover",
    copyLink: "Copiar Link",
  },
  newSheet: {
    title: "Novo Download",
    subtitle: "Cole um ou mais links de pastas ou arquivos do Google Drive.",
    linksLabel: "Links do Drive",
    linksPlaceholder: "https://drive.google.com/drive/folders/...",
    destLabel: "Salvar em",
    choose: "Escolher…",
    recentLabel: "Recentes",
    privateFolder: "Pasta privada (usar cookies)",
    useCookiesFrom: "Cookies de",
    browserOther: "Salvos (_shared.txt)",
    privateHint:
      "Dica: em pastas privadas, clicar no botão da extensão no navegador já envia os cookies da sessão atualizados.",
    cancel: "Cancelar",
    submit: "Baixar",
  },
  extSheet: {
    title: "Link Recebido do Navegador",
    subtitle: "Escolha onde salvar este download do Google Drive.",
    folderKind: "Pasta",
    fileKind: "Arquivo",
    cookiesAttached: (n) => `${n} cookies da sessão anexados`,
    destLabel: "Pasta de destino",
    choose: "Escolher…",
    ignore: "Ignorar",
    download: "Baixar",
  },
  logSheet: {
    title: "Log do Download",
    copy: "Copiar",
    copied: "Copiado",
    close: "Fechar",
    empty: "(nenhuma saída no log ainda)",
  },
  unifiedLog: {
    showLog: "Mostrar Log",
    hideLog: "Ocultar Log",
    allProcesses: "Todos os processos",
    copy: "Copiar",
    copied: "Copiado",
    clear: "Limpar",
    empty: "Aguardando atividade dos processos…",
    followTail: "Ir para o fim",
  },
  settingsModal: {
    title: "Ajustes",
    tabs: {
      general: "Geral",
      downloads: "Downloads",
      permissions: "Permissões",
      advanced: "Avançado",
    },
    defaultDest: "Pasta padrão de destino",
    choose: "Escolher…",
    language: "Idioma",
    langEn: "English",
    langPt: "Português (Brasil)",
    focusOnRequest: "Trazer janela para frente ao receber link",
    focusHint: "Ativa o app automaticamente quando a extensão envia uma pasta.",
    autoResume: "Retomar downloads interrompidos ao abrir",
    autoResumeHint: "Recoloca na fila se o gdown parou enquanto o app estava fechado.",
    tries: "Máximo de tentativas",
    waitSecs: "Espera entre tentativas (segundos)",
    timeoutSecs: "Timeout de conexão (segundos)",
    defaultBrowser: "Navegador padrão para cookies",
    notificationsOn: "Notificar quando um download termina ou falha",
    notificationsHint: "Usa as notificações do macOS; a permissão fica na aba Permissões.",
    gdownPath: "Caminho customizado do gdown",
    gdownAutoPlaceholder: "Auto-detectar (~/.local/share/gdown-click/venv/bin/gdown)",
    gdownDetected: (path, ver) => `Detectado: ${path} (v${ver})`,
    port: "Porta local da ponte da extensão",
    portHint: "Requer reiniciar o app para aplicar uma nova porta.",
    cancel: "Cancelar",
    save: "Salvar",
  },
  permissions: {
    general: "Privacidade do macOS",
    intro:
      "Para baixar com a sua sessão do Google, o app lê o banco de cookies do navegador escolhido. O macOS bloqueia isso até você autorizar.",
    browserAccess: "Acesso aos dados do navegador",
    fullDiskAccess: "Acesso Total ao Disco",
    appDataAccess: "Dados de outros apps",
    statusGranted: "Autorizado",
    statusDenied: "Bloqueado pelo macOS",
    statusUnknown: "Não detectado",
    statusNotApplicable: "Não se aplica",
    statusNotInstalled: "Navegador não instalado",
    openFullDisk: "Abrir Acesso Total ao Disco…",
    openAppData: "Abrir ajustes de Dados de apps…",
    openFiles: "Abrir Arquivos e Pastas…",
    openNotificationSettings: "Abrir ajustes de Notificações…",
    revealApp: "Mostrar app no Finder",
    refresh: "Verificar de novo",
    hint:
      "Arraste o gdown-click.app para a lista de Acesso Total ao Disco e reabra o app. Se o macOS mostrar o diálogo “acessar dados de outros apps”, escolha Permitir.",
    extensionHint:
      "Prefere não dar permissão? Clique no botão do gdown-click no Brave/Chrome — a extensão envia os cookies da sessão e a pasta privada baixa sem Acesso Total ao Disco.",
    cookiesTitle: "Banco de cookies",
    notificationsTitle: "Notificações",
    notificationsGranted: "Permitidas",
    notificationsDenied: "Negadas — libere em Ajustes do Sistema",
    notificationsNotDetermined: "Ainda não solicitadas",
    notificationsNeedsBundle: "Só funciona no .app compilado (tauri dev não tem bundle id)",
    requestNotifications: "Solicitar permissão",
    sendTest: "Enviar notificação de teste",
    testSent: "Notificação de teste enviada",
    testCookies: "Testar cookies",
    testRunning: "Lendo cookies…",
    testOk: (browser, count) => `${browser}: ${count} cookies do Google importados`,
    testFailed: (browser, detail) => `${browser} falhou — ${detail}`,
    profile: (name) => `perfil ${name}`,
    browserReadable: (profile) =>
      profile ? `Banco de cookies legível (${profile})` : "Banco de cookies legível",
  },
  onboarding: {
    title: "Bem-vindo ao gdown-click",
    subtitle:
      "Duas permissões fazem os downloads com a sua conta Google funcionarem. Dá para mudar depois em Ajustes → Permissões.",
    notificationsBody: "Receber um banner quando um download termina ou falha.",
    cookiesBody:
      "Para ler a sessão do Drive no navegador em pastas privadas, o macOS precisa liberar o acesso aos dados do navegador.",
    allowNotifications: "Permitir notificações",
    openFullDisk: "Acesso Total ao Disco…",
    revealApp: "Mostrar app no Finder",
    skip: "Agora não",
    done: "Começar a usar",
    laterHint: "Você pode refazer esta configuração em Ajustes → Permissões.",
  },
  setup: {
    title: "Preparando o gdown",
    subtitle:
      "Só na primeira execução: o app cria o próprio ambiente Python a partir do runtime embutido no aplicativo. Nenhum script à parte.",
    logLabel: "Detalhes",
    retry: "Tentar de novo",
    errorHint: "Não consegui preparar o ambiente. Veja os detalhes abaixo e tente de novo.",
    warnings: "Avisos",
    repair: "Reinstalar gdown",
    repairing: "Reinstalando…",
    repairHint: "Recria o ambiente Python isolado usado pelo app.",
    phases: {
      "checking": "Verificando o ambiente",
      "creating-venv": "Criando o ambiente Python",
      "installing": "Instalando o gdown",
      "verifying": "Conferindo a instalação",
      "registering": "Registrando o host do navegador",
      "done": "Pronto",
      "error": "Algo deu errado",
    },
  },
  toasts: {
    queued: (n) =>
      n === 1 ? "Download adicionado à fila" : `${n} downloads adicionados à fila`,
    alreadyActive: "Este link já está na fila ativa",
    cleared: (n) => `${n} item(ns) finalizado(s) removido(s)`,
    clipboardEmpty: "Área de transferência vazia",
    clipboardNoDriveLink: "Nenhum link do Google Drive encontrado ao colar",
    linkCopied: "Link copiado",
    settingsSaved: "Ajustes salvos",
    requestAccepted: "Download iniciado a partir do navegador",
  },
};

export function getMessages(lang: Lang): Messages {
  return lang === "pt" ? pt : en;
}

export function translatePhase(phase: string, lang: Lang): string {
  if (!phase) return "";
  if (lang === "pt") return phase;
  return en.phaseLabels[phase] ?? phase;
}
