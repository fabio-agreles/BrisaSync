// Idioma da interface — português (padrão) e inglês.
//
// As chaves do dicionário são o **próprio texto em português**. Isso tem duas
// consequências boas:
//   · se faltar tradução, a tela mostra português (nunca uma chave feia tipo
//     "settings.title"), então nada quebra;
//   · quem lê o código vê o texto que o usuário vê, sem consultar tabela.
// A contrapartida é que mudar o texto em português exige atualizar a chave aqui —
// e o texto novo, sem tradução, aparece em português até alguém traduzir.
//
// `scripts/checar-i18n.mjs` lista as chaves usadas no código que ainda não têm
// tradução, para isso não passar batido.
import { useCallback, useSyncExternalStore } from "react";

export type Lang = "pt" | "en";

export const IDIOMAS: { id: Lang; nome: string; nomeNativo: string }[] = [
  { id: "pt", nome: "Português (Brasil)", nomeNativo: "Português" },
  { id: "en", nome: "Inglês", nomeNativo: "English" },
];

let idioma: Lang = "pt";
const ouvintes = new Set<() => void>();

export function idiomaAtual(): Lang {
  return idioma;
}

/** Valor para o atributo `lang` do <html>: "pt-BR" ou "en". */
export function idiomaDoDocumento(lang: Lang): string {
  return lang === "en" ? "en" : "pt-BR";
}

export function definirIdioma(novo: Lang) {
  if (novo !== "pt" && novo !== "en") return;
  if (novo === idioma) return;
  idioma = novo;
  if (typeof document !== "undefined") {
    document.documentElement.lang = idiomaDoDocumento(novo);
  }
  ouvintes.forEach((avisar) => avisar());
}

function inscrever(avisar: () => void) {
  ouvintes.add(avisar);
  return () => {
    ouvintes.delete(avisar);
  };
}

/** Troca `{nome}` pelos valores passados. */
export function traduzir(
  lang: Lang,
  texto: string,
  valores?: Record<string, string | number>,
): string {
  const base = lang === "en" ? (Object.hasOwn(EN, texto) ? EN[texto] : texto) : texto;
  if (!valores) return base;
  return base.replace(/\{(\w+)\}/g, (bruto, nome: string) =>
    nome in valores ? String(valores[nome]) : bruto,
  );
}

/** Tradução fora de componente (formatadores, mensagens montadas em `lib/`). */
export function t(texto: string, valores?: Record<string, string | number>): string {
  return traduzir(idioma, texto, valores);
}

/** Assina as mudanças de idioma: quem usa isto re-renderiza ao trocar. */
export function useIdioma(): Lang {
  return useSyncExternalStore(inscrever, idiomaAtual, idiomaAtual);
}

/** Em componentes: `const t = useT()`. */
export function useT() {
  const lang = useIdioma();
  return useCallback(
    (texto: string, valores?: Record<string, string | number>) => traduzir(lang, texto, valores),
    [lang],
  );
}

/** Locale para Intl/`toLocaleDateString`. */
export function locale(lang: Lang = idioma): string {
  return lang === "en" ? "en-US" : "pt-BR";
}

// ---------------------------------------------------------------------------
// Dicionário: português → inglês.
// Agrupado por tela, na mesma ordem em que o usuário encontra as coisas.
// ---------------------------------------------------------------------------
const EN: Record<string, string> = {
  "Já existe \"{nome}\" nessa pasta da nuvem. Substituir? Uma cópia da versão atual fica guardada por 30 dias em \".brisasync-lixeira/envios/\", dentro da sua conta, numa subpasta com a data de hoje. A aba Arquivos não mostra essa pasta: para recuperar a cópia, use o site ou o app do provedor.":
    "A file named \"{nome}\" already exists in that cloud folder. Replace it? A copy of the current version is kept for 30 days in \".brisasync-lixeira/envios/\", inside your account, in a subfolder named with today's date. The Files tab does not show that folder: to recover the copy, use the provider's website or app.",
  "Arquivo já existe": "File already exists",
  "Já existe a pasta \"{nome}\" na nuvem. Substituir os arquivos iguais? Os substituídos ficam guardados por 30 dias em \".brisasync-lixeira/envios/\", dentro da sua conta, numa subpasta com a data de hoje. A aba Arquivos não mostra essa pasta: para recuperá-los, use o site ou o app do provedor.":
    "A folder named \"{nome}\" already exists in the cloud. Replace the files that match? Replaced files are kept for 30 days in \".brisasync-lixeira/envios/\", inside your account, in a subfolder named with today's date. The Files tab does not show that folder: to recover them, use the provider's website or app.",
  "Pasta já existe": "Folder already exists",
  // ---- comum -------------------------------------------------------------
  Fechar: "Close",
  Cancelar: "Cancel",
  Salvar: "Save",
  "Salvar credenciais": "Save credentials",
  Adicionar: "Add",
  Remover: "Remove",
  Copiar: "Copy",
  Escolher: "Choose",
  Abrir: "Open",
  Nome: "Name",
  Conta: "Account",
  Pastas: "Folders",
  Arquivos: "Files",
  Atividade: "Activity",
  Conflitos: "Conflicts",
  Ajustes: "Settings",
  Lixeira: "Trash",
  "Restaure ou apague de vez o que foi descartado": "Restore or permanently delete what was discarded",
  "Visão geral": "Overview",
  Buscar: "Search",
  "Buscar ações": "Search actions",
  "Buscar ações…": "Search actions…",
  "Paleta de comandos": "Command palette",
  "Nenhuma ação encontrada.": "No actions found.",
  "Dispensar aviso": "Dismiss notification",
  "Algo deu errado.": "Something went wrong.",
  "Ver guia ilustrado": "View illustrated guide",
  "Precisa de ajuda para criar as chaves?": "Need help creating the keys?",
  "Restaurar {arquivo}": "Restore {arquivo}",
  "Abrir {pasta}": "Open {pasta}",
  "Escolha a pasta para restaurar": "Choose folder to restore to",
  "Restaurado para {caminho}": "Restored to {caminho}",
  "Lixeira esvaziada.": "Trash emptied.",
  "Lixeira e versões anteriores": "Trash and previous versions",
  "Versões anteriores": "Previous versions",
  "Versões anteriores de {nome}": "Previous versions of {nome}",
  "{n} versões guardadas": "{n} versions kept",
  "{n} versões guardadas de {arquivo}": "{n} versions kept of {arquivo}",
  "Restaurar {arquivo}, guardada em {quando}": "Restore {arquivo}, kept on {quando}",
  "O que o BrisaSync guardou nos últimos 30 dias ao sincronizar. Neste computador, até 20 por arquivo: as 3 mais recentes sempre, e as outras enquanto couberem em 500 MB. Na nuvem, uma por dia. Versões feitas fora do BrisaSync não aparecem.":
    "What BrisaSync kept over the last 30 days while syncing. On this computer, up to 20 per file: always the latest 3, and the others while they fit in 500 MB. In the cloud, one per day. Versions made outside BrisaSync do not appear.",
  "O que este backup guardou nos últimos 30 dias ao trocar o arquivo. Versões feitas fora do BrisaSync não aparecem.":
    "What this backup kept over the last 30 days when replacing the file. Versions made outside BrisaSync do not appear.",
  "Não foi possível ver as versões guardadas neste computador.": "Couldn't read the versions kept on this computer.",
  "Não foi possível ver as versões guardadas na nuvem.": "Couldn't read the versions kept in the cloud.",
  "Na nuvem ({conta})": "In the cloud ({conta})",
  "Restaurar como cópia": "Restore as a copy",
  "Restaurar como cópia a versão guardada em {quando}":
    "Restore the version kept on {quando} as a copy",
  "Guardada em {quando}": "Kept on {quando}",
  "Guardada entre {de} e {ate}": "Kept between {de} and {ate}",
  "Restaurar como cópia a versão guardada entre {de} e {ate}":
    "Restore the version kept between {de} and {ate} as a copy",
  "A data é o dia em que a versão deu lugar a outra ou foi apagada: o conteúdo é de antes.":
    "The date is the day the version was replaced or deleted: its content is from before that.",
  "Restaurando…": "Restoring…",
  "Cópia criada: {caminho}": "Copy created: {caminho}",
  "Procurando na nuvem…": "Looking in the cloud…",
  "Nenhuma versão guardada. Quando uma sincronização trocar ou apagar este arquivo, a versão antiga aparece aqui.":
    "No versions kept. When a sync replaces or deletes this file, the old version appears here.",
  "Escolher onde pôr": "Choose where to put it",
  "Escolher onde pôr a versão guardada em {quando}": "Choose where to put the version kept on {quando}",
  "Escolher onde pôr a versão guardada entre {de} e {ate}":
    "Choose where to put the version kept between {de} and {ate}",
  "A cópia fica ao lado do arquivo, ou na pasta que você escolher, com a data no nome. O arquivo atual não muda.":
    "The copy is placed next to the file, or in the folder you choose, with the date in its name. The current file does not change.",
  "Arquivos sobrescritos ou apagados neste computador ficam guardados por até 30 dias.":
    "Files overwritten or deleted on this computer are kept for up to 30 days.",
  "Lixeira na nuvem": "Cloud trash",
  "Para voltar à versão anterior de um arquivo das suas pastas, abra Arquivos e clique no relógio ao lado dele. O que foi apagado na nuvem não aparece lá: recupere pelo site do provedor, nessa pasta.":
    "To go back to a previous version of a file in your folders, open Files and click the clock next to it. What was deleted in the cloud does not show up there: get it back from the provider's website, in that folder.",
  "Na nuvem, o que a sincronização ou o backup apaga ou substitui fica guardado por 30 dias e ocupa espaço da conta, na pasta .brisasync-lixeira.":
    "In the cloud, whatever syncing or a backup deletes or replaces is kept for 30 days and takes up space in the account, in the .brisasync-lixeira folder.",
  "Calculando…": "Calculating…",
  "Não foi possível medir: {erro}": "Couldn't measure: {erro}",
  "Vazia": "Empty",
  "{tamanho} em 1 arquivo": "{tamanho} in 1 file",
  "{tamanho} em {n} arquivos": "{tamanho} in {n} files",
  "Esvaziando…": "Emptying…",
  "Esvaziar a lixeira na nuvem de {conta}": "Empty the cloud trash of {conta}",
  "Esvaziar a lixeira na nuvem de {conta}?": "Empty the cloud trash of {conta}?",
  "Saem da lixeira na nuvem desta conta, com as versões anteriores guardadas nela: {quanto}.":
    "Removed from this account's cloud trash, along with the previous versions kept in it: {quanto}.",
  "A exclusão é definitiva: os arquivos não passam pela lixeira do Google Drive e não dá para recuperá-los. Se a conta não puder apagar de vez (num drive compartilhado, por exemplo), eles vão para a lixeira do Google Drive.":
    "This is permanent: the files skip the Google Drive trash and cannot be recovered. If the account can't delete permanently (in a shared drive, for example), they go to the Google Drive trash.",
  "A exclusão é definitiva: os arquivos não passam pela lixeira do OneDrive e não dá para recuperá-los. Se a conta não puder apagar de vez, eles vão para a lixeira do OneDrive.":
    "This is permanent: the files skip the OneDrive recycle bin and cannot be recovered. If the account can't delete permanently, they go to the OneDrive recycle bin.",
  "Foi para a lixeira do Google Drive: o espaço só volta quando ela for esvaziada lá.":
    "It went to the Google Drive trash: the space only comes back once it's emptied there.",
  "Foi para a lixeira do OneDrive: o espaço só volta quando ela for esvaziada lá.":
    "It went to the OneDrive recycle bin: the space only comes back once it's emptied there.",
  "Em alguns provedores, a cota leva alguns minutos para mostrar o espaço liberado.":
    "With some providers, the quota takes a few minutes to show the freed space.",
  "Medir de novo a lixeira na nuvem de {conta}": "Measure the cloud trash of {conta} again",
  "Lixeira na nuvem medida.": "Cloud trash measured.",
  "Uma parte fica para depois: há pastas sincronizando ou envios em andamento.":
    "Some of it is left for later: folders are syncing or uploads are in progress.",
  "Os arquivos vão para os arquivos excluídos do Dropbox, que não contam no seu espaço.":
    "The files go to Dropbox's deleted files, which don't count against your space.",
  "Os arquivos vão para os arquivos excluídos do servidor, que não contam na sua cota, mas ocupam o disco do servidor até ele os apagar.":
    "The files go to the server's deleted files, which don't count against your quota but take up the server's disk until it deletes them.",
  "A lixeira de pastas que estiverem sincronizando agora fica para depois.":
    "The trash of folders that are syncing right now is left for later.",
  "Lixeira na nuvem de {conta} esvaziada.": "Cloud trash of {conta} emptied.",
  "Esvaziar lixeira": "Empty trash",
  "Nenhum arquivo na lixeira.": "No files in trash.",
  "Restaurar": "Restore",
  "Intervalo desta pasta": "Folder sync interval",
  "Padrão": "Default",
  "1 min": "1 min",
  "5 min": "5 min",
  "30 min": "30 min",
  "60 min": "60 min",
  "Retoma automaticamente às {hora}.": "Resumes automatically at {hora}.",
  "Pausar por tempo": "Timed pause",
  "Pausar por…": "Pause for…",
  "15 min": "15 min",
  "Até amanhã": "Until tomorrow",
  "Em caso de conflito": "On conflict",
  "O que fazer quando o mesmo arquivo muda nos dois lados. Não vale para pastas de backup.":
    "What to do when the same file changes on both sides. Does not apply to backup folders.",
  "Perguntar": "Ask",
  "Mais recente": "Newer",
  "Nuvem": "Cloud",
  "Local": "Local",
  "Buscar na atividade...": "Search activity...",
  "Ocorreu um erro inesperado na interface. Você pode recarregar a janela para continuar.":
    "An unexpected interface error occurred. You can reload the window to continue.",
  "Recarregar": "Reload",
  "Falta uma parte do BrisaSync": "Part of BrisaSync is missing",
  "Sem ela, nada sincroniza. Reinstale o BrisaSync.":
    "Nothing syncs without it. Reinstall BrisaSync.",
  "Sincroniza na bandeja": "Keeps syncing in the tray",
  "Fechar a janela não interrompe as pastas.":
    "Closing the window does not stop the folders.",
  "Modo demonstração": "Demo mode",
  "Dados simulados, sem contas reais.": "Simulated data, no real accounts.",
  "sincronização simples": "simple syncing",
  "Tudo em dia": "All up to date",
  "Uma pasta com erro": "A folder has an error",
  "{n} pastas com erro": "{n} folders have errors",
  "Ver o problema": "See the problem",
  Pausado: "Paused",
  "Sincronizando 1 tarefa": "Syncing 1 job",
  "Sincronizando {n} tarefas": "Syncing {n} jobs",
  "Abrir visão geral": "Open overview",
  "Abrir busca de ações": "Open action search",
  "Ativar tema escuro": "Switch to dark theme",
  "Ativar tema claro": "Switch to light theme",
  "Tema escuro": "Dark theme",
  "Tema claro": "Light theme",
  Hoje: "Today",
  Ontem: "Yesterday",
  agora: "just now",
  nunca: "never",
  "há {n} min": "{n} min ago",
  "há {n} h": "{n} h ago",
  "há {n} dia": "{n} day ago",
  "há {n} dias": "{n} days ago",

  // ---- doações (Pix) -----------------------------------------------------
  "Ajude a manter o projeto": "Help keep the project going",
  "Gratuito e de código aberto. Se ele é útil para você, considere uma contribuição voluntária via Pix.":
    "Free and open source. If it helps you, consider a voluntary contribution via Pix.",
  "Este aplicativo é gratuito e de código aberto. Seu desenvolvimento envolve investimento financeiro, tempo e dedicação.":
    "This application is free and open source. Its development takes money, time and dedication.",
  "Se ele é útil para você, considere fazer uma contribuição voluntária via Pix. Seu apoio ajuda a manter o projeto e a desenvolver novas melhorias.":
    "If it is useful to you, consider a voluntary contribution via Pix. Your support helps keep the project alive and fund new improvements.",
  "Obrigado por fazer parte dessa história!":
    "Thank you for being part of this story!",
  "Doar com Pix": "Donate with Pix",
  "Copiar código Pix": "Copy Pix code",
  "Código Pix copiado. Cole no app do banco.":
    "Pix code copied. Paste it in your bank app.",
  "Não foi possível copiar o código Pix.": "Could not copy the Pix code.",
  "Chave Pix": "Pix key",
  "QR code para doação via Pix": "QR code for donations via Pix",
  "Aponte a câmera do celular para o QR ou use o botão abaixo para copiar o código e colar no app do banco em":
    "Point your phone camera at the QR code, or copy the code below and paste it in your bank app under",
  "Pix → Pix copia e cola": "Pix → Pix copy and paste",

  // ---- títulos das telas (topo) ----------------------------------------
  "O estado das suas pastas em uma olhada": "The state of your folders at a glance",
  "Navegue pela nuvem sem baixar nada": "Browse the cloud without downloading anything",
  "Sincronização e backup de cada pasta":
    "Sync and backup for each folder",
  "Envios, conflitos e erros em ordem": "Uploads, conflicts and errors in order",
  "Nada é sobrescrito sem você ver": "Nothing is overwritten without you seeing it",
  "Contas, banda e comportamento do app": "Accounts, bandwidth and app behavior",

  // ---- avisos (toasts) --------------------------------------------------
  "Histórico de atividade limpo.": "Activity history cleared.",
  "Sincronização retomada.": "Sync resumed.",
  "Sincronização iniciada.": "Sync started.",
  "Sincronização pausada.": "Sync paused.",
  "Adicione uma pasta antes de sincronizar.": "Add a folder before syncing.",
  "Pasta ativada.": "Folder enabled.",
  "Pasta desativada.": "Folder disabled.",
  "Pasta removida.": "Folder removed.",
  "Pasta adicionada. Sincronizando pela primeira vez…":
    "Folder added. Syncing for the first time…",
  "BrisaSync abrirá junto com o sistema.": "BrisaSync will start with the system.",
  "Início automático desativado.": "Autostart disabled.",
  "Conta “{nome}” removida.": "Account “{nome}” removed.",
  "Conta “{nome}” conectada.": "Account “{nome}” connected.",
  "Conflito resolvido: {arquivo}": "Conflict resolved: {arquivo}",
  "Limites salvos.": "Limits saved.",
  "Essa regra já existe.": "That rule already exists.",
  "Caminho copiado.": "Path copied.",
  "Não foi possível copiar.": "Could not copy.",

  // ---- paleta de comandos ----------------------------------------------
  "Ir para": "Go to",
  Geral: "General",
  "Contas e Avançado": "Accounts & Advanced",
  "Sincronização": "Sync",
  "Sistema": "System",
  "Sincronizar agora": "Sync now",
  "Retomar sincronização": "Resume sync",
  "Pausar tudo": "Pause all",
  "Adicionar pasta": "Add folder",
  "Conectar conta": "Connect account",
  "Sair do BrisaSync": "Quit BrisaSync",
  "Sair do BrisaSync?": "Quit BrisaSync?",
  "Sair e interromper": "Quit and stop syncing",
  "Continuar em segundo plano": "Keep running in the background",
  "A sincronização está rodando agora. Se o app for encerrado no meio, a próxima execução pode precisar refazer a comparação da pasta inteira.":
    "A sync is running right now. If the app quits in the middle, the next run may have to compare the whole folder again.",
  "Há um envio ou download da aba Arquivos em andamento. Se o app for encerrado agora, ele é interrompido e o arquivo fica incompleto.":
    "An upload or download from the Files tab is in progress. If the app quits now, it stops and the file is left incomplete.",
  "Fechar a janela encerra o app": "Closing the window quits the app",
  "Desligado, a janela some e o BrisaSync continua sincronizando na bandeja.":
    "Left off, the window disappears and BrisaSync keeps syncing from the tray.",
  "Sair da janela interrompe a sincronização. O aviso da bandeja deixa de aparecer.":
    "Leaving the window stops syncing. The tray notice no longer appears.",

  // ---- visão geral ------------------------------------------------------
  "Sincronização pausada": "Sync paused",
  "Sincronizando agora": "Syncing now",
  "Nada foi perdido: retome quando quiser.": "Nothing was lost: resume whenever you want.",
  "{n} tarefa em andamento": "{n} job running",
  "{n} tarefas em andamento": "{n} jobs running",
  "Última verificação {tempo}": "Last check {tempo}",
  "Adicione uma pasta para começar.": "Add a folder to get started.",
  "Retomar": "Resume",
  "Velocidade": "Speed",
  "Transferido": "Transferred",
  "Pastas ativas": "Active folders",
  "{a} de {b}": "{a} of {b}",
  "Na fila": "In the queue",
  "Verificando alterações…": "Checking for changes…",
  "Comparando arquivos locais e da nuvem.": "Comparing local and cloud files.",
  "Nada para transferir": "Nothing to transfer",
  "A sincronização está pausada.": "Syncing is paused.",
  "Todas as pastas ativas estão atualizadas.": "All active folders are up to date.",
  "Verificar novamente": "Check again",
  "faltam {tempo}": "{tempo} left",
  "Atividade recente": "Recent activity",
  "Dados copiados por dia": "Data copied per day",
  "Dados copiados nos últimos {n} dias": "Data copied in the last {n} days",
  "A contagem começa nesta versão do BrisaSync. Os números aparecem depois da próxima cópia.":
    "Counting starts with this version of BrisaSync. The numbers appear after the next copy.",
  "Soma sincronização, backup e cópias pela aba Arquivos, mesmo as interrompidas.":
    "Adds up syncing, backup and copies from the Files tab, even interrupted ones.",
  "Arquivos enviados": "Files sent",
  "Arquivos recebidos": "Files received",
  "{n} dias": "{n} days",
  "Total": "Total",
  "Dados": "Data",
  "Dia": "Day",
  "Ver tudo": "See all",
  "Nada por aqui ainda.": "Nothing here yet.",
  "Contas": "Accounts",
  "1 pasta": "1 folder",
  "{n} pastas": "{n} folders",
  "atenção": "attention",
  "conectada": "connected",
  "Conectada": "Connected",
  "Progresso da sincronização": "Sync progress",
  "Calculando o total…": "Calculating total…",
  "Não foi possível ler a lixeira.": "Could not read the trash.",
  "Não foi possível verificar os conflitos": "Could not check for conflicts",
  "Nada foi alterado. Tente de novo em instantes.": "Nothing was changed. Try again in a moment.",
  "Nenhuma pasta": "No folders",
  "Nenhuma pasta ativa": "No active folders",
  "Aguardando a 1ª sincronização": "Waiting for the 1st sync",
  "Aguardando a primeira sincronização": "Waiting for the first sync",
  "Ative uma pasta em Pastas para sincronizar.": "Turn on a folder in Folders to sync.",
  "Ela começa na próxima rodada, ou toque em Sincronizar agora.": "It starts on the next run, or tap Sync now.",
  "Remova as pastas desta conta, depois remova a conta em Visão geral → Contas e conecte de novo.": "Remove the folders that use this account, then remove the account in Overview → Accounts and connect it again.",
  "Pasta protegida pelo OneDrive": "Folder protected by OneDrive",
  "Desmarque essa pasta em Escolher subpastas ou sincronize uma subpasta específica.":
    "Uncheck that folder in Choose subfolders or sync a specific subfolder.",
  "Conta OneDrive incompleta": "Incomplete OneDrive account",
  "O BrisaSync tenta completar sozinho. Se voltar, remova a conta em Visão geral → Contas e conecte de novo.": "BrisaSync tries to complete it on its own. If it comes back, remove the account in Overview → Accounts and connect it again.",
  "A sincronização parou no meio": "The sync stopped midway",
  "Tente de novo. Se repetir, reinicie o BrisaSync.": "Try again. If it repeats, restart BrisaSync.",
  "Confira a internet. O BrisaSync tenta de novo na próxima rodada automática.": "Check your internet. BrisaSync tries again on the next automatic run.",
  "Confira a internet e toque em tentar de novo.": "Check your internet and try again.",
  "Aguarde alguns minutos e toque em tentar de novo.": "Wait a few minutes and try again.",
  "Ir para Contas": "Go to Accounts",
  "{erro} — Abrir Contas ({pasta})": "{erro} — Open Accounts ({pasta})",
  // Texto da atividade de demonstração (modo `npm run dev`); no app real o
  // backend já grava a frase no idioma da hora.
  "pessoal:Projetos está em dia": "pessoal:Projetos is up to date",
  "Relatório final.docx tem duas versões": "Relatório final.docx has two versions",
  "trabalho:Documentos · cota da conta excedida": "trabalho:Documentos · account quota exceeded",
  "Autorização expirada": "Authorization expired",
  "Sem conexão com a nuvem": "No connection to the cloud",
  "Sem espaço": "Out of space",
  "Libere espaço na nuvem ou neste computador e tente de novo.": "Free up space in the cloud or on this computer and try again.",
  "O provedor pediu uma pausa": "The provider asked for a pause",
  "Aguarde alguns minutos. A próxima sincronização continua de onde parou.": "Wait a few minutes. The next sync picks up where it left off.",
  "Sem permissão": "No permission",
  "Confira se o BrisaSync pode ler e gravar nesta pasta.": "Check that BrisaSync can read and write this folder.",
  "Pasta não encontrada": "Folder not found",
  "A pasta pode ter sido apagada ou renomeada. Remova o par e adicione de novo.": "The folder may have been deleted or renamed. Remove the pair and add it again.",
  "Uma execução anterior não terminou": "A previous run did not finish",
  "Tente de novo: a trava é removida na próxima sincronização.": "Try again: the lock is removed on the next sync.",
  "Precisa refazer a comparação": "Needs a fresh comparison",
  "Ressincronizar compara as duas pastas do zero. Arquivos apagados desde a última sincronização voltam.":
    "Resyncing compares both folders from scratch. Files deleted since the last sync come back.",
  "{erro} — Tentar de novo em {pasta}": "{erro} — Try again on {pasta}",
  "sem pasta": "no folder",
  "Remover conta": "Remove account",
  "Remover a conta {nome}": "Remove account {nome}",
  "Nenhuma conta ainda": "No accounts yet",
  "Conecte Google Drive, OneDrive, Dropbox ou Nextcloud para começar.":
    "Connect Google Drive, OneDrive, Dropbox, or Nextcloud to get started.",
  "Armazenamento": "Storage",
  "Lendo a cota…": "Reading the quota…",
  "não consegui ler agora": "could not read it now",
  "uso não informado": "usage not reported",
  "desatualizada": "out of date",
  "Atualizar o espaço usado": "Refresh storage used",
  "tentar de novo": "try again",
  "{n}% usado": "{n}% used",
  "Nuvem quase cheia": "Cloud almost full",
  "Nuvem praticamente cheia": "Cloud nearly out of space",
  "{a} usados": "{a} used",
  "Gerenciar": "Manage",
  "Nenhuma pasta ativa.": "No active folders.",
  "erro": "error",
  "ressincronizar": "resync",
  "em dia": "up to date",
  "Sincronizar esta pasta": "Sync this folder",
  "Sincronizar {pasta}": "Sync {pasta}",
  "Remover {nome}?": "Remove {nome}?",
  "Outros programas deste computador que usam a conexão “{nome}” também deixam de funcionar.":
    "Other programs on this computer that use the “{nome}” connection also stop working.",
  "Abrir Pastas": "Open Folders",
  "O BrisaSync apaga o acesso a esta conta neste computador. Nenhum arquivo é apagado, nem na nuvem nem no disco.":
    "BrisaSync deletes the access to this account on this computer. No file is deleted, in the cloud or on disk.",
  "Esta conta ainda tem pasta configurada. Remova a pasta antes para não deixar um par de sincronização apontando para uma conta que não existe.":
    "This account still has a folder set up. Remove the folder first so no sync pair points at an account that no longer exists.",
  "Para voltar depois, é só conectar de novo (o navegador abre para a autorização).":
    "To come back later, just connect again (the browser opens for authorization).",

  // ---- conectar conta / adicionar pasta ---------------------------------
  "“Erro 403: access_denied” (app em teste)":
    "“Error 403: access_denied” (app being tested)",
  "No Console do Google, em Público (Audience), quem administra o projeto precisa adicionar esta conta aos usuários de teste ou clicar em Publicar app (Publish app).":
    "In the Google Console, under Audience, whoever manages the project must add this account to the test users or click Publish app.",
  "“Erro 400: redirect_uri_mismatch”":
    "“Error 400: redirect_uri_mismatch”",
  "“Erro 403: org_internal”":
    "“Error 403: org_internal”",
  "O projeto é Interno: entre com uma conta da organização ou mude o público para Externo, em Público (Audience).":
    "The project is Internal: sign in with an account from the organization or change the audience to External, under Audience.",
  "“Erro 400: admin_policy_enforced”":
    "“Error 400: admin_policy_enforced”",
  "É uma conta de empresa ou escola: o administrador precisa liberar o acesso.":
    "This is a work or school account: the administrator has to allow access.",
  "Aviso de que o Google não verificou o app":
    "Warning that Google hasn’t verified the app",
  "Clique em Avançado e depois em Acessar. Faça isso só se o projeto for seu ou de alguém em quem você confia.":
    "Click Advanced and then Go to the app. Do this only if the project is yours or belongs to someone you trust.",
  "Autorize de novo e escolha a mesma conta Google que criou o projeto.":
    "Authorize again and choose the same Google account that created the project.",
  "Procure o código do erro na página do Google.":
    "Look for the error code on the Google page.",
  "Cancelar a espera e voltar a autorizar":
    "Stop waiting and go back to authorizing",
  "Entrei com uma conta diferente da que criou o projeto pessoal":
    "I signed in with an account other than the one that created the personal project",
  "O cliente OAuth precisa ser do tipo App para computador (Desktop app). Crie um desse tipo e importe o JSON dele.":
    "The OAuth client must be a Desktop app. Create one of that type and import its JSON.",
  "Nada apareceu":
    "Nothing showed up",
  "Durante a espera, clique em Copiar link e cole no navegador deste computador. Se a espera já terminou, autorize de novo para gerar outro link.":
    "While waiting, click Copy link and paste it into a browser on this computer. If the wait is already over, authorize again to get a new link.",
  "Esta caixa fecha sozinha ao concluir.":
    "This dialog closes by itself when done.",
  "O navegador não abriu. Copie o link e cole nele.":
    "The browser did not open. Copy the link and paste it there.",
  "Link copiado":
    "Link copied",
  "Copiar link":
    "Copy link",
  "O link só vale neste computador.":
    "The link only works on this computer.",
  "Não foi possível copiar. Selecione o link abaixo e copie.":
    "Could not copy. Select the link below and copy it.",
  "O que apareceu na página do Google?":
    "What showed up on the Google page?",
  "Cancelar a espera e ir para esse passo":
    "Stop waiting and go to that step",
  "Ir para esse passo":
    "Go to that step",
  "Endereço do servidor": "Server URL",
  "Usuário": "Username",
  "Senha de aplicativo": "App password",
  "Gere uma senha de aplicativo em Segurança nas configurações da sua conta Nextcloud.":
    "Generate an app password under Security in your Nextcloud account settings.",
  "A autorização acontece no navegador. O BrisaSync nunca vê sua senha.":
    "Authorization happens in your browser. BrisaSync never sees your password.",
  "Aguardando a autorização no navegador — {tempo} de {prazo}.":
    "Waiting for authorization in the browser — {tempo} of {prazo}.",
  "Esta caixa fecha sozinha ao concluir. Se o navegador não abriu, clique em Cancelar e tente de novo.":
    "This dialog closes by itself when done. If the browser did not open, click Cancel and try again.",
  "Como contornar":
    "How to work around it",
  "Aguardando autorização…": "Waiting for authorization…",
  "Conectar": "Connect",
  "No navegador, digite o caminho manualmente.": "In the browser, type the path manually.",
  "Escolha a pasta local": "Choose the local folder",
  "Conecte uma conta primeiro.": "Connect an account first.",
  "Escolha a pasta local.": "Choose the local folder.",
  "Pasta na nuvem": "Cloud folder",
  "Projetos (vazio = a conta inteira)": "Projects (empty = the whole account)",
  "Projetos (vazio = o início da conta)": "Projects (empty = the top of the account)",
  "Escolha na lista ou digite o caminho (vazio = o início da conta).":
    "Pick from the list or type the path (empty = the top of the account).",
  "Usar o início da conta": "Use the top of the account",
  "Escolha na lista ou digite o caminho (vazio = a conta inteira).":
    "Pick from the list or type the path (empty = the whole account).",
  "Subir um nível": "Go up one level",
  "Início": "Home",
  "Usar {caminho}": "Use {caminho}",
  "Usar “{pasta}”": "Use “{pasta}”",
  "Usar a conta inteira": "Use the whole account",
  "Lendo a nuvem…": "Reading the cloud…",
  "Nenhuma subpasta aqui.": "No subfolders here.",
  "Entrar em {pasta}": "Open {pasta}",
  "Entrar": "Open",
  "Pasta local": "Local folder",
  "/home/você/BrisaSync/Projetos": "/home/you/BrisaSync/Projects",
  "A pasta é criada se não existir.": "The folder is created if it does not exist.",

  // ---- pastas -----------------------------------------------------------
  "Suas pastas":
    "Your folders",
  "Cada pasta liga uma pasta da nuvem a uma pasta local.":
    "Each folder links a cloud folder to a local folder.",
  "Conecte uma conta antes de escolher pastas.": "Connect an account before choosing folders.",
  "Nenhuma pasta ainda": "No folders yet",
  "Escolha uma pasta na nuvem e uma pasta local. O BrisaSync mantém as duas iguais ou guarda em uma o backup da outra.":
    "Pick a cloud folder and a local folder. BrisaSync keeps both identical, or keeps a backup of one in the other.",
  "Conta inteira": "Whole account",
  "{erro} — Ressincronizar {pasta}": "{erro} — Resync {pasta}",
  // Resync só com confirmação (auditoria da rc.4)
  "Clique para tentar de novo.": "Click to try again.",
  "Ressincronizar {pasta}?": "Resync {pasta}?",
  "O BrisaSync perdeu a base de comparação desta pasta e precisa comparar os dois lados do zero, juntando o que existe em cada um.":
    "BrisaSync lost the comparison baseline for this folder and needs to compare both sides from scratch, merging what exists on each.",
  "Arquivos apagados de um lado desde a última sincronização voltam a aparecer. Quando um arquivo difere, fica a versão mais nova, e a outra vai para a lixeira.":
    "Files deleted on one side since the last sync will come back. When a file differs, the newer version is kept and the other goes to the trash.",
  "Ressincronizar": "Resync",
  "desativada": "disabled",
  "precisa ressincronizar": "needs resync",
  "primeira sincronização": "first sync",
  "sincronizando": "syncing",
  "na fila": "queued",
  "Começa quando a outra pasta terminar.": "Starts when the other folder finishes.",
  "Começa quando a outra pasta terminar: {pasta}.": "Starts when the other folder finishes: {pasta}.",
  "Sincronizando agora: {pastas}.": "Syncing now: {pastas}.",
  "Na fila: começa quando a outra pasta terminar.": "Queued: starts when the other folder finishes.",
  "em dia · {tempo}": "up to date · {tempo}",
  "Abrir pasta local": "Open local folder",
  "Desativar": "Disable",
  "Ativar": "Enable",
  "Pasta {pasta} ativa": "Folder {pasta} on",
  "Nas pastas de dois sentidos, as mudanças de um lado vão para o outro.":
    "In two-way folders, changes on one side go to the other.",
  "Remover pasta?": "Remove folder?",
  "Rede": "Network",
  "Proxy": "Proxy",
  "do sistema": "system default",
  "Salvar proxy": "Save proxy",
  "Vazio = usa o proxy do sistema (HTTP_PROXY). Vale para a sincronização, a checagem da nuvem, o login e as atualizações. Ex.: http://proxy.empresa:3128":
    "Empty = uses the system proxy (HTTP_PROXY). Applies to syncing, cloud checks, sign-in and updates. E.g. http://proxy.company:3128",
  "Use um proxy http:// ou https://.": "Use an http:// or https:// proxy.",
  "Endereço de proxy inválido. Ex.: http://proxy.empresa:3128":
    "Invalid proxy address. E.g. http://proxy.company:3128",
  "Proxy salvo. Vale para as próximas sincronizações.": "Proxy saved. It applies to the next syncs.",
  "Proxy removido: o BrisaSync usa o do sistema.": "Proxy removed: BrisaSync uses the system one.",
  "Confirmar as exclusões?": "Confirm the deletions?",
  "Restaurar os arquivos": "Restore the files",
  "Confirmar exclusões": "Confirm deletions",
  "Clique para escolher: confirmar as exclusões ou restaurar os arquivos.":
    "Click to choose: confirm the deletions or restore the files.",
  "{erro} — Decidir sobre as exclusões em {pasta}": "{erro} — Decide about the deletions in {pasta}",
  "Confirmar as alterações?": "Confirm the changes?",
  "Confirmar alterações": "Confirm changes",
  "Clique para escolher: confirmar as alterações ou ressincronizar.":
    "Click to choose: confirm the changes or resync.",
  "{erro} — Decidir sobre as alterações em {pasta}": "{erro} — Decide about the changes in {pasta}",
  "Na última sincronização de {pasta}, todos os arquivos de um dos lados apareceram como alterados de uma vez, e o BrisaSync parou por segurança. Isso costuma vir de uma mudança de relógio ou de horário de verão, ou de a pasta ter sido copiada de novo por cima.":
    "In the last sync of {pasta}, all files on one side showed up as changed at once, so BrisaSync stopped to be safe. This usually comes from a clock or daylight saving time change, or from the folder being copied over again.",
  "Se as alterações são suas, confirme e elas serão copiadas para o outro lado, junto com as exclusões que houver, sem o limite de segurança de exclusões. Se não tem certeza, ressincronize: em cada arquivo fica a versão mais nova, e a outra é guardada na lixeira.":
    "If the changes are yours, confirm and they will be copied to the other side, along with any deletions, without the deletion safety limit. If you are not sure, resync: each file keeps its newest version, and the other one is kept in the trash.",
  "A última sincronização de {pasta} apagaria muitos arquivos de uma vez em um dos lados, e o BrisaSync parou por segurança.":
    "The last sync of {pasta} would delete many files at once on one side, so BrisaSync stopped to be safe.",
  "Se foi você que apagou, confirme e as exclusões serão aplicadas no outro lado. Se não foi, restaure: os arquivos que sumiram voltam a partir do lado que ainda os tem.":
    "If you deleted them, confirm and the deletions will be applied to the other side. If you didn't, restore: the missing files come back from the side that still has them.",
  "A pasta local": "The local folder",
  "não será apagada nem enviada. Apenas o par de sincronização sai do BrisaSync.":
    "will not be deleted or uploaded. Only the sync pair is removed from BrisaSync.",
  "Escolher subpastas": "Choose subfolders",
  "Mais ações de {pasta}": "More actions for {pasta}",
  "{n} subpasta ignorada": "{n} subfolder excluded",
  "{n} subpastas ignoradas": "{n} subfolders excluded",
  "Desmarque as subpastas que não devem ser baixadas para este computador.":
    "Uncheck subfolders that should not be downloaded to this computer.",
  "Nenhuma subpasta encontrada aqui.": "No subfolders found here.",
  "Início da pasta": "Top of the folder",
  "Salvar seleção": "Save selection",
  "Seleção salva. A próxima sincronização aplicará os filtros.":
    "Selection saved. The next sync will apply the filters.",

  // ---- arquivos ---------------------------------------------------------
  "Enviar arquivos para a nuvem": "Upload files to the cloud",
  "Enviando {atual} de {total}…": "Uploading {atual} of {total}…",
  "Solte aqui para enviar para {conta}:{caminho}": "Drop here to upload to {conta}:{caminho}",
  "Arquivos e pastas serão enviados para a pasta aberta.":
    "Files and folders will be uploaded to the open folder.",
  "Enviado para {conta}:{caminho}.": "Uploaded to {conta}:{caminho}.",
  "{n} arquivos enviados para {conta}:{caminho}.": "{n} files uploaded to {conta}:{caminho}.",
  "Demonstração: {caminho} entrou na lista.": "Demo: {caminho} was added to the list.",
  "Escolha a pasta para baixar": "Choose the folder to download to",
  "Baixado para {caminho}": "Downloaded to {caminho}",
  "1 arquivo baixado para {caminho}": "1 file downloaded to {caminho}",
  "{n} arquivos baixados para {caminho}": "{n} files downloaded to {caminho}",
  "Baixar selecionados ({n})": "Download selected ({n})",
  "Limpar seleção": "Clear selection",
  "Selecionar todos os arquivos": "Select all files",
  "Selecionar {nome}": "Select {nome}",
  "Conecte uma conta para navegar": "Connect an account to browse",
  "Seus arquivos aparecem aqui sem precisar baixar nada antes.":
    "Your files show up here without downloading anything first.",
  "Filtrar nesta pasta": "Filter this folder",
  "Filtrar arquivos": "Filter files",
  "Enviar arquivos desta pasta do computador": "Upload files from this computer into this folder",
  "Enviar": "Upload",
  "Atualizar": "Refresh",
  "Atualizar listagem": "Refresh listing",
  "1 item": "1 item",
  "{n} itens": "{n} items",
  " · {n} sem tamanho informado": " · {n} without a reported size",
  "Listando {conta}:{caminho}": "Listing {conta}:{caminho}",
  "Nada encontrado": "Nothing found",
  "Pasta vazia": "Empty folder",
  "Nenhum item corresponde a “{busca}”.": "No item matches “{busca}”.",
  "Esta pasta não tem arquivos na nuvem. Você pode enviar um agora.":
    "This folder has no files in the cloud. You can upload one now.",
  "Tamanho": "Size",
  "Modificado": "Modified",
  "Ações": "Actions",
  "Baixar para o computador": "Download to this computer",
  "Baixar arquivo": "Download file",
  "Copiar caminho": "Copy path",
  "Copiar comando": "Copy command",
  "Comando copiado.": "Command copied.",
  "Não foi possível copiar o comando.": "Could not copy the command.",
  "Instalado pelo gerenciador de pacotes: atualize pelo terminal com o comando abaixo.":
    "Installed through the package manager: update from the terminal with the command below.",
  "Enviar e baixar arquivos avulsos não substitui uma pasta de sincronização: para manter tudo igual nos dois lados, crie um par em":
    "Uploading and downloading individual files is no substitute for a sync folder: to keep both sides identical, create a pair in",
  "Voltar um nível": "Go up one level",

  // ---- atividade --------------------------------------------------------
  "Tudo": "All",
  "Envios": "Uploads",
  "Downloads": "Downloads",
  "Erros": "Errors",
  "Apagar todo o histórico": "Delete the whole history",
  "Limpar": "Clear",
  "Nada registrado": "Nothing recorded",
  "As sincronizações, os backups, os conflitos e os erros aparecem aqui em ordem.":
    "Syncs, backups, conflicts and errors appear here in order.",
  "ocultar": "hide",
  "ver arquivos": "see files",
  "mostrar mais": "show more",
  "Todas as contas": "All accounts",
  "e mais {n} não listados": "and {n} more not listed",
  "Pasta:": "Folder:",
  "Limpar a atividade?": "Clear the activity?",
  "Limpando…": "Clearing…",
  "Limpar tudo": "Clear everything",
  "O histórico de envios, downloads, conflitos e erros é apagado deste computador. Os arquivos não são tocados — nem aqui, nem na nuvem.":
    "The history of uploads, downloads, conflicts and errors is erased from this computer. The files are not touched — not here, not in the cloud.",
  "São {n} registros. As próximas sincronizações voltam a aparecer normalmente.":
    "That is {n} entries. The next syncs show up normally again.",
  "São 1 registro. As próximas sincronizações voltam a aparecer normalmente.":
    "That is 1 entry. The next syncs show up normally again.",

  // ---- rótulos de arquivos (lib/files.ts) -------------------------------
  enviado: "sent",
  enviados: "sent",
  baixado: "downloaded",
  baixados: "downloaded",
  "apagado na nuvem": "deleted in the cloud",
  "apagados na nuvem": "deleted in the cloud",
  "apagado aqui": "deleted here",
  "apagados aqui": "deleted here",

  // ---- conflitos --------------------------------------------------------
  "Conflitos de sincronização": "Sync conflicts",
  "O mesmo arquivo mudou nos dois lados. As duas versões foram guardadas: escolha qual fica.":
    "The same file changed on both sides. Both versions were kept: choose which one stays.",
  "Detalhes técnicos": "Technical details",
  "Verificar de novo": "Check again",
  "Verificando…": "Checking…",
  "Nenhum conflito": "No conflicts",
  "Quando o mesmo arquivo muda dos dois lados, o BrisaSync avisa aqui em vez de escolher sozinho. Pastas de backup não têm conflitos.":
    "When the same file changes on both sides, BrisaSync tells you here instead of choosing by itself. Backup folders have no conflicts.",
  "Na nuvem": "In the cloud",
  "Neste computador": "On this computer",
  "versão não encontrada": "version not found",
  "Abrir pasta": "Open folder",
  "Manter da nuvem": "Keep the cloud version",
  "Manter deste computador": "Keep this computer's version",
  "Manter as duas": "Keep both",
  "Manter a versão da nuvem?": "Keep the cloud version?",
  "Manter a versão deste computador?": "Keep this computer's version?",
  "Manter as duas versões?": "Keep both versions?",
  "As duas cópias continuam na pasta, renomeadas com “(nuvem)” e “(local)”. A próxima sincronização envia o resultado para a nuvem.":
    "Both copies stay in the folder, renamed with “(nuvem)” and “(local)”. The next sync sends the result to the cloud.",
  "Resolver": "Resolve",

  // ---- ajustes ----------------------------------------------------------
  "Nenhuma conta conectada.": "No account connected.",
  "Autorizada com o seu projeto OAuth": "Authorized with your OAuth project",
  "cota própria": "own quota",
  "Autorizada com o projeto OAuth do BrisaSync":
    "Authorized with the BrisaSync OAuth project",
  "cota do BrisaSync": "BrisaSync quota",
  "Autorizada no projeto compartilhado antigo: conecte a conta de novo com um projeto seu para ter uma cota própria.":
    "Authorized on the old shared project: connect the account again with a project of your own to get your own quota.",
  "projeto antigo · reconectar": "old project · reconnect",
  "Motor de sincronização": "Sync engine",
  "Versão": "Version",
  "indisponível": "unavailable",
  "Você está no modo demonstração (navegador).": "You are in demo mode (browser).",
  "Falta uma parte do BrisaSync, e sem ela nada sincroniza. Reinstale o aplicativo.":
    "Part of BrisaSync is missing, and nothing syncs without it. Reinstall the app.",
  "Limite de envio": "Upload limit",
  "Vazio = sem limite. Ex.: 5M, 800k.": "Empty = no limit. E.g.: 5M, 800k.",
  "Limite de download": "Download limit",
  "Aplicado na próxima sincronização.": "Applied on the next sync.",
  "Salvar limites": "Save limits",
  "Regras de ignorar": "Ignore rules",
  "Temporários": "Temporary files",
  "Arquivos passageiros, downloads pela metade e arquivos que o sistema cria nas pastas.":
    "Short-lived files, unfinished downloads and files the system creates inside folders.",
  "Programação": "Programming",
  "Histórico do Git, bibliotecas baixadas e arquivos de apoio das ferramentas.":
    "Git history, downloaded libraries and support files created by tools.",
  "Office": "Office",
  "Arquivos de trava que o Office e o LibreOffice criam enquanto um documento está aberto.":
    "Lock files that Office and LibreOffice create while a document is open.",
  "Mais opções": "More options",
  "Horário, bateria, rede limitada, banda e proxy":
    "Hours, battery, metered network, bandwidth and proxy",
  Banda: "Bandwidth",
  "Algumas destas regras já estão na lista.": "Some of these rules are already on the list.",
  "Modelo {nome}": "{nome} preset",
  "Ligar o modelo {nome}?": "Turn on the {nome} preset?",
  "Desligar o modelo {nome}?": "Turn off the {nome} preset?",
  "Ligar modelo": "Turn on preset",
  "Desligar modelo": "Turn off preset",
  "Estas regras entram na lista: {regras}": "These rules are added to the list: {regras}",
  "Estas regras saem da lista: {regras}": "These rules are removed from the list: {regras}",
  "O que já está na nuvem continua lá, mas o que as regras deixam de fora para de ser atualizado.":
    "What is already in the cloud stays there, but whatever the rules leave out stops being updated.",
  "Os arquivos que estas regras deixavam de fora voltam a ser sincronizados.":
    "The files these rules left out are synced again.",
  "Na próxima sincronização, cada pasta confere tudo de novo — pode demorar mais que o normal.":
    "On the next sync, each folder checks everything again — it may take longer than usual.",
  "Versão de teste: pode ter falhas.": "Test version: it may have bugs.",
  "Versão de teste: pode ter falhas. Se algo der errado, conte em github.com/fabio-agreles/BrisaSync/issues.":
    "Test version: it may have bugs. If something goes wrong, tell us at github.com/fabio-agreles/BrisaSync/issues.",
  "Valem para todas as pastas. Ao mudar as regras, a próxima sincronização de cada pasta confere tudo de novo — pode demorar mais que o normal.":
    "They apply to every folder. When the rules change, each folder's next sync checks everything again — it may take longer than usual.",
  "Adicionar regra": "Add rule",
  "Remover regra {regra}": "Remove rule {regra}",
  "nova regra, ex.: *.iso": "new rule, e.g.: *.iso",
  "Nova regra de ignorar": "New ignore rule",
  "Aparência e Notificações": "Appearance & Notifications",
  "Aplicativo e Sistema": "App & System",
  "Idioma": "Language",
  "Vale na hora, sem reiniciar o app.": "Applies right away, no restart needed.",
  Português: "Portuguese",
  English: "English",
  "Português (Brasil)": "Portuguese (Brazil)",
  "Inglês": "English",
  Tema: "Theme",
  "Segue sua preferência neste computador.": "Follows your preference on this computer.",
  Claro: "Light",
  Escuro: "Dark",
  "Notificações": "Notifications",
  "Avisar sobre conflitos, falhas e nuvem quase cheia.":
    "Warn about conflicts, failures and a cloud that is almost full.",
  "Sincronizar sozinho": "Sync on its own",
  "Verifica as pastas e envia mudanças locais sem você pedir. Reage a arquivos novos em segundos e confere a nuvem no intervalo escolhido.":
    "Checks the folders and uploads local changes without being asked. Reacts to new files within seconds and checks the cloud at the chosen interval.",
  "Sincronizar automaticamente": "Sync automatically",
  "Conferir a nuvem a cada": "Check the cloud every",
  "Mudanças locais entram na hora; este intervalo pega o que mudou do outro lado.":
    "Local changes go in right away; this interval picks up what changed on the other side.",
  "Intervalo da sincronização automática": "Automatic sync interval",
  "1 minuto": "1 minute",
  "5 minutos": "5 minutes",
  "15 minutos": "15 minutes",
  "30 minutos": "30 minutes",
  "1 hora": "1 hour",
  "Perguntar antes de apagar muitos arquivos": "Ask before deleting many files",
  "Para e pergunta antes de apagar mais que isto ou mais da metade da pasta. Em pastas muito grandes, só a partir de 1% dos arquivos.":
    "Stops and asks before deleting more than this or more than half of the folder. In very large folders, only from 1% of the files on.",
  "Limite de exclusões de uma vez": "Deletion limit",
  "100 arquivos": "100 files",
  "500 arquivos": "500 files",
  "1000 arquivos": "1000 files",
  "Só se passar da metade": "Only if more than half",
  "Quando sincronizar sozinho": "When to sync on its own",
  "Vale só para o que o BrisaSync faz sozinho: “Sincronizar agora” funciona sempre. O que mudar durante a espera é sincronizado depois.":
    "Applies only to what BrisaSync does on its own: “Sync now” always works. Whatever changes while waiting is synced afterwards.",
  "Só neste horário": "Only during these hours",
  "Começa e termina na hora deste computador. Pode passar da meia-noite.":
    "Starts and ends by this computer's clock. It can go past midnight.",
  "Com os dois horários iguais, sincroniza o dia todo.": "With both times equal, it syncs all day.",
  "Início do horário": "Start time",
  "Fim do horário": "End time",
  até: "to",
  "Início do horário para sincronizar sozinho": "Start time to sync on its own",
  "Fim do horário para sincronizar sozinho": "End time to sync on its own",
  "Esperar a tomada com pouca bateria": "Wait for power when the battery is low",
  "Na tomada, ou num computador sem bateria, nunca espera.":
    "Plugged in, or on a computer without a battery, it never waits.",
  Desligado: "Off",
  "Abaixo de {n}%": "Below {n}%",
  "abaixo de {n}%": "below {n}%",
  "Esperar em rede limitada": "Wait on a metered network",
  "Para o celular usado como internet e outras redes que o sistema marca como limitadas.":
    "For a phone used as a hotspot and other networks the system marks as metered.",
  "Este sistema não informa ao BrisaSync quando a rede é limitada.":
    "This system does not tell BrisaSync when the network is metered.",
  "Esperando o horário": "Waiting for the scheduled time",
  "Esperando a tomada": "Waiting for power",
  "Rede limitada": "Metered network",
  esperando: "waiting",
  "esperando o horário": "waiting for the scheduled time",
  "esperando a tomada": "waiting for power",
  "rede limitada": "metered network",
  "As mudanças são copiadas no horário escolhido nos Ajustes.":
    "Changes sync during the hours set in Settings.",
  "A bateria está abaixo do limite dos Ajustes: as mudanças são copiadas quando você ligar na tomada.":
    "The battery is below the limit in Settings: changes sync when you plug in.",
  "Esta rede está marcada como limitada no sistema: as mudanças são copiadas em outra rede.":
    "The system marks this network as metered: changes sync on another network.",
  "“Sincronizar agora” continua funcionando.": "“Sync now” still works.",
  "Tentar de novo sozinho": "Retry on its own",
  "Repete a sincronização até 3 vezes (15 s, 60 s, 180 s) quando a falha parece ser de rede ou de limite do provedor.":
    "Repeats the sync up to 3 times (15 s, 60 s, 180 s) when the failure looks like a network or provider limit problem.",
  "Repetir falhas transitórias": "Retry transient failures",
  "Abrir com o sistema": "Start with the system",
  "Aguardando o sistema confirmar…": "Waiting for the system to confirm…",
  "Inicia minimizado na bandeja.": "Starts minimized in the tray.",
  "Iniciar com o sistema": "Start with the system",
  "Configuração": "Configuration",
  "Perfis e histórico do BrisaSync.": "BrisaSync profiles and history.",
  "Abrindo {caminho}": "Opening {caminho}",
  "Interrompe a sincronização até abrir de novo.": "Stops syncing until you open it again.",
  Sair: "Quit",
  "Avançado · Dropbox": "Advanced · Dropbox",
  "seu app": "your app",
  "app do BrisaSync": "BrisaSync app",
  "app compartilhado": "shared app",
  "app próprio": "own app",
  "Autorizada com o seu app do Dropbox": "Authorized with your Dropbox app",
  "App em uso": "App in use",
  "sem app key (app compartilhado)": "no app key (shared app)",
  "O Dropbox aplica o limite de requisições por app. Com um app seu no Dropbox App Console, a cota é só sua — e dá para restringir o acesso a uma única pasta (App folder).":
    "Dropbox applies its request limit per app. With your own app in the Dropbox App Console, the quota is yours alone — and you can restrict access to a single folder (App folder).",
  "Este build já usa o app do próprio BrisaSync no Dropbox. Preencha os campos abaixo só se quiser usar um app seu.":
    "This build already uses BrisaSync's own Dropbox app. Fill in the fields below only if you want to use an app of your own.",
  "Novas contas do Dropbox neste computador usam o app que você colou abaixo.":
    "New Dropbox accounts on this computer use the app you pasted below.",
  "Sem app próprio, o login do Dropbox usa um app compartilhado. Crie o seu para a cota ser só sua.":
    "Without your own app, Dropbox sign-in uses a shared app. Create yours so the quota is yours alone.",
  "1. Em dropbox.com/developers/apps, crie um app com Scoped access. 2. Em Permissions, marque account_info.read, files.metadata.read e .write, files.content.read e .write. 3. Em Redirect URIs, adicione http://localhost:53682/. 4. Cole aqui o App key e o App secret.":
    "1. At dropbox.com/developers/apps, create an app with Scoped access. 2. Under Permissions, check account_info.read, files.metadata.read and .write, files.content.read and .write. 3. Under Redirect URIs, add http://localhost:53682/. 4. Paste the App key and App secret here.",
  "Contas do Dropbox já conectadas continuam no app com que foram autorizadas: remova as pastas que usam a conta, remova a conta e conecte de novo para usar o app novo.":
    "Dropbox accounts already connected stay on the app they were authorized with: remove the folders that use the account, remove the account and connect it again to use the new app.",
  ", neste computador. O app secret de um app instalado não é um cofre: o retorno do login é protegido por PKCE.":
    ", on this computer. The app secret of an installed app is not a vault: the sign-in callback is protected by PKCE.",
  "Preencha o app key e o app secret juntos — ou deixe os dois em branco.":
    "Fill in the app key and app secret together — or leave both blank.",
  "O app key e o app secret não têm espaços — confira se colou só os valores.":
    "The app key and app secret have no spaces — check that you pasted only the values.",
  "App do Dropbox salvo. Contas do Dropbox já conectadas precisam ser conectadas de novo.":
    "Dropbox app saved. Dropbox accounts already connected need to be connected again.",
  "App do Dropbox apagado. Novas contas voltam a usar o app padrão.":
    "Dropbox app cleared. New accounts go back to the default app.",
  "Salvar app do Dropbox": "Save Dropbox app",
  "Precisa de ajuda para criar o app?": "Need help creating the app?",
  "Avançado · Google Drive": "Advanced · Google Drive",
  "seu projeto": "your project",
  "projeto do BrisaSync": "BrisaSync project",
  "projeto compartilhado": "shared project",
  "O Google cobra a cota de requisições por minuto no projeto OAuth usado na autorização. O projeto compartilhado é usado por muita gente e vive estourado — daí a sincronização arrastar mesmo com banda sobrando.":
    "Google charges the requests-per-minute quota to the OAuth project used for authorization. The shared project is used by many people and is always maxed out — which is why sync crawls even with bandwidth to spare.",
  "Projeto em uso": "Project in use",
  "sem client_id (projeto compartilhado)": "no client_id (shared project)",
  "Esta versão já usa o projeto OAuth do próprio BrisaSync: a cota é a do aplicativo. Preencha os campos abaixo só se quiser usar um projeto seu.":
    "This version already uses BrisaSync's own OAuth project: the quota is the app's. Fill in the fields below only if you want to use a project of your own.",
  "As contas Google deste computador usam o projeto que você colou abaixo.":
    "The Google accounts on this computer use the project you pasted below.",
  "Sem projeto próprio, a cota é a do projeto compartilhado. Crie o seu para a fila ser só sua.":
    "Without your own project, the quota is the shared project's. Create yours so the queue is only yours.",
  "1. Crie um projeto no Google Cloud, ative a Drive API e configure a tela de consentimento. 2. Em Credenciais, crie um ID do cliente OAuth do tipo app para computador. 3. Cole aqui os dois valores.":
    "1. Create a project in Google Cloud, enable the Drive API and set up the consent screen. 2. Under Credentials, create an OAuth client ID of type desktop app. 3. Paste both values here.",
  "As contas Google já conectadas continuam no projeto com que foram autorizadas: remova as pastas que usam a conta, remova a conta em Visão geral → Contas e conecte de novo. O navegador pede a autorização uma vez.":
    "Google accounts already connected stay on the project they were authorized with: remove the folders that use the account, remove the account under Overview → Accounts and connect again. The browser asks for authorization once.",
  "Contas conectadas antes desta mudança só passam a usar as credenciais novas depois de removidas e conectadas de novo.":
    "Accounts connected before this change only use the new credentials after being removed and connected again.",
  "Fica salvo em": "Saved in",
  ", neste computador. Projeto no modo Testing do Google expira a autorização em 7 dias; publicar o app evita reautorizar toda semana.":
    " on this computer. A project in Google's Testing mode expires authorization in 7 days; publishing the app avoids reauthorizing every week.",
  "Preencha o client_id e o client_secret juntos — ou deixe os dois em branco.":
    "Fill in client_id and client_secret together — or leave both blank.",
  "O client_id do Google termina em .apps.googleusercontent.com.":
    "Google's client_id ends with .apps.googleusercontent.com.",
  "Credenciais salvas. As contas conectadas agora precisam ser autorizadas de novo.":
    "Credentials saved. Connected accounts now need to be authorized again.",
  "Credenciais apagadas. O Google Drive volta a usar o projeto do BrisaSync.":
    "Credentials deleted. Google Drive goes back to using the BrisaSync project.",
  "Credenciais apagadas. O Google Drive volta a usar o projeto compartilhado.":
    "Credentials deleted. Google Drive goes back to using the shared project.",
  "Ocultar segredo": "Hide secret",
  "Mostrar segredo": "Show secret",
  Ocultar: "Hide",
  Mostrar: "Show",
  Sobre: "About",
  "Atualizações": "Updates",
  "Atualizar agora": "Update now",
  "Atualizar agora?": "Update now?",
  "Há uma sincronização em andamento. Atualizar agora interrompe a sincronização; ela recomeça quando o app abrir de novo. Continuar?":
    "A sync is in progress. Updating now interrupts it; it starts again when the app reopens. Continue?",
  "Baixando…": "Downloading…",
  "Atualização baixada em {caminho}": "Update downloaded to {caminho}",
  "A versão {versao} já está publicada.": "Version {versao} is already published.",
  "Consulta a última versão publicada no repositório do projeto.":
    "Checks the latest version published in the project repository.",
  "A versão {versao} está disponível.": "Version {versao} is available.",
  "Você está na versão mais nova.": "You are on the newest version.",
  "Atualização disponível": "Update available",
  "Novo": "New",
  "Procurar atualizações sozinho": "Check for updates automatically",
  "Ao abrir e uma vez por dia, o app pergunta ao GitHub a última versão e avisa quando houver uma nova.":
    "On launch and once a day, the app asks GitHub for the latest version and lets you know when there is a new one.",
  "Desligado, o GitHub só é consultado quando você clica em Verificar.":
    "When off, GitHub is only asked when you click Check.",
  Baixar: "Download",
  "Procurando…": "Checking…",
  Verificar: "Check",
  "Relatório de diagnóstico": "Diagnostics report",
  "Contas, pastas, ajustes e os últimos erros num arquivo de texto — sem senhas nem tokens. Útil ao abrir um problema no projeto.":
    "Accounts, folders, settings and the latest errors in a text file — no passwords or tokens. Useful when opening an issue in the project.",
  "Relatório salvo em {caminho}": "Report saved to {caminho}",
  Privacidade: "Privacy",
  "Os acessos das contas ficam só neste computador. O BrisaSync não envia dados para servidores próprios.":
    "Account access stays on this computer only. BrisaSync does not send data to servers of its own.",

  // ---- atividade gerada pelo backend (títulos fixos) --------------------
  "Sincronização concluída": "Sync finished",
  "Falha na sincronização": "Sync failed",
  "Backup iniciado": "Backup started",
  "Backup concluído": "Backup finished",
  "Backup incompleto": "Backup incomplete",
  "Links fora do backup": "Links left out of the backup",
  "Links fora da sincronização": "Links left out of the sync",
  "Confira o seu backup": "Check your backup",
  "Cópia anterior ainda em andamento": "Previous copy still running",
  "Falha no backup": "Backup failed",
  "Versões devolvidas": "Versions put back",
  "Versões ainda não devolvidas": "Versions not put back yet",
  "Versões guardadas na lixeira": "Versions kept in the trash",
  "Falha": "Failure",
  "Falha ao retomar": "Could not resume",
  "Conta conectada": "Account connected",
  "Conta removida": "Account removed",
  "Lixeira na nuvem esvaziada": "Cloud trash emptied",
  "Lixeira na nuvem esvaziada (parte foi para a lixeira do provedor)":
    "Cloud trash emptied (some went to the provider's trash)",
  "Pasta adicionada": "Folder added",
  "Trava antiga removida": "Old lock removed",
  // Gravada na Atividade por versões até a 1.2.1.
  "Trava antiga do bisync removida": "Old lock removed",
  "Ressincronização iniciada": "Resync started",
  "Configuração recuperada": "Configuration recovered",
  "Conta OneDrive reconfigurada": "OneDrive account reconfigured",
  "Nova tentativa agendada": "Retry scheduled",
  "Não foi possível repetir": "Could not retry",
  "Sincronização automática": "Automatic sync",
  "Todas as tarefas foram paradas.": "All jobs were stopped.",
  "As pastas ativas voltaram a sincronizar.": "Active folders are syncing again.",
  "mantida a versão da nuvem": "kept the cloud version",
  "mantida a versão local": "kept the local version",
  "mantidas as duas versões": "kept both versions",
  // títulos usados só pelo backend de demonstração (navegador)
  "3 arquivos enviados": "3 files uploaded",
  "Conflito detectado": "Conflict detected",
  "Todas as pastas ativas estão em dia.": "All active folders are up to date.",
  // onboarding
  "Bem-vindo ao BrisaSync": "Welcome to BrisaSync",
  "Quase pronto para sincronizar": "Almost ready to sync",
  "Configurar depois": "Set up later",
  "Escolher primeira pasta": "Choose first folder",
  "Conectar primeira conta": "Connect first account",
  "Sua conta já está conectada. Agora escolha uma pasta para sincronizar ou fazer backup.":
    "Your account is connected. Now choose a folder to sync or back up.",
  "Sincronize suas pastas com Google Drive, OneDrive, Dropbox ou Nextcloud, ou faça backup delas, em dois passos simples.":
    "Sync your folders with Google Drive, OneDrive, Dropbox or Nextcloud, or back them up, in two simple steps.",
  "Conectar uma conta na nuvem": "Connect a cloud account",
  "Google Drive, OneDrive, Dropbox ou Nextcloud via login direto.":
    "Google Drive, OneDrive, Dropbox, or Nextcloud via direct sign-in.",
  "Escolher a primeira pasta": "Choose the first folder",
  "Escolha a pasta da nuvem, a do computador e se elas ficam iguais ou se uma é o backup da outra.":
    "Pick the cloud folder, the computer folder, and whether they stay identical or one is the backup of the other.",
  // Tarefa 10 da auditoria
  "{enviados} de {total} arquivos enviados para {conta}:{caminho}.":
    "{enviados} of {total} files uploaded to {conta}:{caminho}.",
  "Nenhum arquivo enviado.": "No file uploaded.",
  "Essa pasta está sincronizando agora. Tente de novo quando a rodada terminar.":
    "That folder is syncing right now. Try again when the round finishes.",
  "Já existe na nuvem uma pasta (ou arquivo) com o nome \"{nome}\". Renomeie antes de enviar.":
    "A folder (or file) named \"{nome}\" already exists in the cloud. Rename it before uploading.",
  // Tarefa 11 da auditoria
  "Alterações salvas.": "Changes saved.",
  "Pastas que esperam uma decisão sua ficaram de fora. Decida em Pastas.":
    "Folders waiting for your decision were skipped. Decide in Folders.",
  // Tarefa 12 da auditoria
  "Preparando a sincronização…": "Preparing to sync…",
  "Veja o motivo em Pastas.": "See the reason in Folders.",
  "Não foi possível ler a cota.": "Could not read the quota.",
  "Tentar de novo": "Try again",
  "Fecha ao sair": "Quits on close",
  "Fechar a janela encerra o app.": "Closing the window quits the app.",
  "Intervalo da pasta salvo.": "Folder interval saved.",
  "Esvaziar a lixeira?": "Empty the trash?",
  "Esvaziar": "Empty",
  "Os arquivos da lixeira e as versões anteriores guardadas neste computador são apagados de vez, e não dá para restaurá-los depois.":
    "The files in the trash and the previous versions kept on this computer are deleted for good and can't be restored later.",
  "Algumas pastas estão sincronizando; a lixeira delas fica para depois.":
    "Some folders are syncing; their trash will be emptied later.",
  "A cópia deste computador vai para “Lixeira e versões anteriores”, na tela Lixeira, e dá para restaurá-la. A versão da nuvem volta ao nome original.":
    "This computer's copy goes to “Trash and previous versions”, on the Trash screen, and can be restored. The cloud version returns to the original name.",
  "A cópia descartada fica em “Lixeira e versões anteriores”, na tela Lixeira.":
    "The discarded copy is kept in “Trash and previous versions”, on the Trash screen.",
  "A cópia descartada fica na lixeira do provedor, não na tela Lixeira.":
    "The discarded copy is kept in the provider's trash, not on the Trash screen.",
  "•••••••• (salvo)": "•••••••• (saved)",
  "Apagar credenciais": "Remove credentials",
  "Para apagar as credenciais, use \"Apagar credenciais\".":
    "To remove the credentials, use \"Remove credentials\".",
  "Credenciais apagadas.": "Credentials deleted.",
  // Revisão final da auditoria
  "A cópia da nuvem vai para a lixeira do provedor (a do próprio serviço, fora do BrisaSync). A cópia local dessa versão fica em “Lixeira e versões anteriores”, na tela Lixeira, e dá para restaurá-la. A versão local volta ao nome original.":
    "The cloud copy goes to the provider's own trash (the service's, outside BrisaSync). The local copy of that version is kept in “Trash and previous versions”, on the Trash screen, and can be restored. The local version returns to the original name.",
  // Versão candidata (RC)
  "Versão candidata: pronta para uso, salvo problemas de última hora.":
    "Release candidate: ready to use, barring last-minute issues.",
  "Versão candidata: pronta para uso, salvo problemas de última hora. Se algo der errado, conte em github.com/fabio-agreles/BrisaSync/issues.":
    "Release candidate: ready to use, barring last-minute issues. If something goes wrong, tell us at github.com/fabio-agreles/BrisaSync/issues.",
  "Nome da conta":
    "Account name",
  "Ex.: {exemplo}":
    "e.g., {exemplo}",
  "Drive pessoal":
    "Personal Drive",
  "OneDrive do trabalho":
    "Work OneDrive",
  "Dropbox pessoal":
    "Personal Dropbox",
  "Nextcloud de casa":
    "Home Nextcloud",
  "É o nome que aparece no BrisaSync. Escolha um que diferencie esta conta das outras.":
    "This is the name shown in BrisaSync. Pick one that tells this account apart from the others.",
  "No próximo passo você escolhe o projeto do Google que vai autorizar esta conta.":
    "In the next step you choose the Google project that will authorize this account.",
  // DropboxSetupWizard
  "Adicione também o endereço de reserva:":
    "Also add the fallback address:",
  "Ainda na aba Settings, copie o App key e o App secret (clique em Show para ver o secret) e cole aqui:":
    "Still in the Settings tab, copy the App key and App secret (click Show to see the secret) and paste them here:",
  "App do BrisaSync":
    "BrisaSync app",
  "App do Dropbox":
    "Dropbox app",
  "App próprio do Dropbox":
    "Your own Dropbox app",
  "Conecta direto, sem configurar nada. O app do BrisaSync ainda aceita no máximo 500 contas no total, e o Dropbox pode recusar conexões novas antes disso.":
    "Connects right away, nothing to set up. The BrisaSync app still accepts at most 500 accounts in total, and Dropbox may refuse new connections before that.",
  "Copiar o App key e o App secret":
    "Copy the App key and App secret",
  "Criar app no Dropbox":
    "Create app on Dropbox",
  "Criar o app":
    "Create the app",
  "Crie um app seu no Dropbox, em uns 5 minutos, só para esta conta. A cota de requisições fica só sua e o limite do app do BrisaSync não se aplica.":
    "Create your own Dropbox app, in about 5 minutes, just for this account. The request quota is yours alone and the BrisaSync app's limit does not apply.",
  "Dê um nome único (ex.: BrisaSync de Ana) e clique em Create app.":
    "Give it a unique name (e.g., Ana's BrisaSync) and click Create app.",
  "Em Choose an API, selecione Scoped access.":
    "Under Choose an API, select Scoped access.",
  "Em Choose the type of access, escolha Full Dropbox para sincronizar qualquer pasta. App folder limita o app a uma pasta só, em Apps.":
    "Under Choose the type of access, choose Full Dropbox to sync any folder. App folder limits the app to a single folder, under Apps.",
  "Entre no Dropbox com a conta que você quer sincronizar e abra:":
    "Sign in to Dropbox with the account you want to sync and open:",
  "Já tenho um app: colar o App key e o App secret":
    "I already have an app: paste the App key and App secret",
  "Marcar as permissões":
    "Check the permissions",
  "Na aba Permissions do app, marque estas permissões e clique em Submit:":
    "In the app's Permissions tab, check these permissions and click Submit:",
  "Na aba Settings, em OAuth 2 → Redirect URIs, cole este endereço e clique em Add:":
    "In the Settings tab, under OAuth 2 → Redirect URIs, paste this address and click Add:",
  "O App secret fica salvo só neste computador e vale só para esta conta.":
    "The App secret is saved only on this computer and applies only to this account.",
  "O Dropbox compara letra por letra: a porta 53682 e a barra no final precisam estar iguais.":
    "Dropbox compares character by character: port 53682 and the trailing slash must match.",
  "Registrar o endereço de retorno":
    "Register the redirect address",
  "Se mudar as permissões depois, o Dropbox pede uma autorização nova: remova a conta no BrisaSync e conecte de novo.":
    "If you change the permissions later, Dropbox requires a new authorization: remove the account in BrisaSync and connect it again.",
  "Seu app de Ajustes":
    "Your app from Settings",
  "Usa o app do Dropbox que você salvou em Ajustes → Avançado.":
    "Uses the Dropbox app you saved in Settings → Advanced.",
  "Ver o app em Ajustes → Avançado":
    "See the app in Settings → Advanced",
  // DriveSetupWizard
  "Autorizar a conta":
    "Authorize the account",
  "Criar o projeto pessoal":
    "Create the personal project",
  "Importar as credenciais":
    "Import the credentials",
  "(já abre no projeto {projeto})":
    "(opens in project {projeto})",
  "Abra o Console com a mesma conta Google que você quer sincronizar:":
    "Open the Console with the same Google account you want to sync:",
  "Abrir a Google Drive API":
    "Open the Google Drive API",
  "Abrir Acesso a dados (Data Access)":
    "Open Data Access",
  "Abrir o Google Auth Platform":
    "Open Google Auth Platform",
  "Abrir Público (Audience)":
    "Open Audience",
  "Adicionar os usuários de teste":
    "Add the test users",
  "Antes de fechar, clique em Download JSON e importe o arquivo abaixo.":
    "Before closing, click Download JSON and import the file below.",
  "Ativar a Google Drive API":
    "Enable the Google Drive API",
  "Cada conta Google precisa do próprio projeto pessoal. Para conectar outra conta, repita este caminho com ela.":
    "Each Google account needs its own personal project. To connect another account, repeat this path with it.",
  "Clique em Adicionar ou remover escopos (Add or remove scopes) e cole este escopo:":
    "Click Add or remove scopes and paste this scope:",
  "Clique em Ativar (Enable). Se aparecer Gerenciar (Manage), ela já está ativa.":
    "Click Enable. If you see Manage, it is already enabled.",
  "Clique em Atualizar (Update) e depois em Salvar (Save).":
    "Click Update, then Save.",
  "Configurar a tela de consentimento":
    "Set up the consent screen",
  "Configurar projeto compartilhado":
    "Set up a shared project",
  "Confira no seletor do topo da página que o projeto novo está selecionado antes de seguir.":
    "Check in the selector at the top of the page that the new project is selected before moving on.",
  "Contas Gmail comuns ou de organizações diferentes.":
    "Regular Gmail accounts or accounts from different organizations.",
  "Copiado":
    "Copied",
  "Criar cliente OAuth":
    "Create OAuth client",
  "Criar o cliente e baixar o JSON":
    "Create the client and download the JSON",
  "Criar o projeto":
    "Create the project",
  "Criar projeto no Console":
    "Create project in the Console",
  "Dê um nome (ex.: BrisaSync) e clique em Criar (Create).":
    "Give it a name (e.g., BrisaSync) and click Create.",
  "Dê um nome, por exemplo BrisaSync, e clique em Criar (Create).":
    "Give it a name, for example BrisaSync, and click Create.",
  "e clique em Começar (Get started).":
    "and click Get started.",
  "Em modo de teste, o Google encerra a autorização a cada 7 dias e o BrisaSync pede para autorizar de novo. Para evitar isso, clique em Publicar app (Publish app) na mesma página. O app publicado sem verificação mostra o aviso de app não verificado e aceita até 100 contas.":
    "In testing mode, Google ends the authorization every 7 days and BrisaSync asks you to authorize again. To avoid this, click Publish app on the same page. A published app without verification shows the unverified app warning and accepts up to 100 accounts.",
  "Em Público (Audience), escolha a opção que combina com as suas contas:":
    "Under Audience, choose the option that fits your accounts:",
  // Erros do arquivo JSON de credenciais (parseGoogleCredentialsJson)
  "O arquivo não é um JSON válido.": "The file is not valid JSON.",
  "Formato de credenciais não reconhecido.": "Unrecognized credentials format.",
  "Este arquivo é de uma conta de serviço (Service Account), que não é compatível com o BrisaSync. Baixe as credenciais de um cliente OAuth do tipo Desktop app.":
    "This file belongs to a Service Account, which BrisaSync does not support. Download the credentials of an OAuth client of type Desktop app.",
  'Este arquivo é de um cliente Web application. O BrisaSync precisa de um cliente do tipo "Desktop app". Crie um novo cliente OAuth do tipo Desktop app e baixe o JSON dele.':
    'This file belongs to a Web application client. BrisaSync needs a "Desktop app" client. Create a new OAuth client of type Desktop app and download its JSON.',
  "O arquivo não contém um client_id.": "The file does not contain a client_id.",
  "O arquivo não contém um client_secret.": "The file does not contain a client_secret.",
  "O client_id não termina em .apps.googleusercontent.com — verifique se escolheu o arquivo correto.":
    "The client_id does not end with .apps.googleusercontent.com — check that you picked the right file.",
  "Em Tipo de aplicativo (Application type), escolha App para computador (Desktop app).":
    "Under Application type, choose Desktop app.",
  "Em Usuários de teste (Test users), adicione o e-mail de cada conta Google que vai conectar ao BrisaSync.":
    "Under Test users, add the email of each Google account that will connect to BrisaSync.",
  "Entre no Console do Google com a conta que vai administrar o projeto. Ela não precisa ser uma das contas sincronizadas.":
    "Sign in to the Google Console with the account that will manage the project. It does not need to be one of the synced accounts.",
  "Escolha uma conta que esteja na lista de usuários de teste do projeto.":
    "Choose an account that is on the project's test user list.",
  "Etapas do guia":
    "Guide steps",
  "Externo (External)":
    "External",
  "Externo começa em modo de teste (Testing). Você vai adicionar as contas na etapa de usuários de teste.":
    "External starts in Testing mode. You will add the accounts in the test users step.",
  "Guarde o arquivo. Para conectar outra conta deste projeto depois, escolha Já tenho um cliente OAuth e importe o mesmo arquivo.":
    "Keep the file. To connect another account to this project later, choose I already have an OAuth client and import the same file.",
  "Importar o JSON":
    "Import the JSON",
  "Importe o JSON ou cole o Client ID e o Client Secret de um projeto que já está configurado.":
    "Import the JSON or paste the Client ID and Client Secret of a project that is already set up.",
  "Importe o JSON que você baixou na última etapa do guia.":
    "Import the JSON you downloaded in the last step of the guide.",
  "Interno (Internal)":
    "Internal",
  "Interno não tem limite de usuários, não expira a autorização e não passa por verificação do Google.":
    "Internal has no user limit, does not expire the authorization and does not go through Google verification.",
  "Já fiz tudo isso: importar o JSON":
    "I've done all this: import the JSON",
  "Já tenho um cliente OAuth":
    "I already have an OAuth client",
  "Leva uns 10 minutos no Console do Google. Depois, todas as contas autorizadas usam o mesmo arquivo de credenciais.":
    "Takes about 10 minutes in the Google Console. After that, every authorized account uses the same credentials file.",
  "Liberar o acesso ao Drive":
    "Allow Drive access",
  "Na janela que abrir, clique em Baixar JSON (Download JSON). Esse arquivo é o que o BrisaSync vai importar.":
    "In the window that opens, click Download JSON. That file is what BrisaSync will import.",
  "O Client Secret fica salvo só neste computador e nunca é enviado ao BrisaSync.":
    "The Client Secret is saved only on this computer and is never sent to BrisaSync.",
  "Preencha o nome do app (ex.: BrisaSync) e o e-mail de suporte.":
    "Fill in the app name (e.g., BrisaSync) and the support email.",
  "Prefiro colar o Client ID e o Client Secret":
    "I'd rather paste the Client ID and Client Secret",
  "Projeto compartilhado":
    "Shared project",
  "Próximo":
    "Next",
  "Público do projeto":
    "Project audience",
  "Se aparecer o aviso de app não verificado, clique em Avançado e depois em Acessar. O app é o seu próprio projeto.":
    "If the unverified app warning appears, click Advanced and then Go to the app. The app is your own project.",
  "Selecione Create a new project, escolha Desktop app, dê um nome ao cliente OAuth (ex.: BrisaSync) e clique em Continue.":
    "Select Create a new project, choose Desktop app, name the OAuth client (e.g., BrisaSync) and click Continue.",
  "Só contas do mesmo Google Workspace que é dono do projeto.":
    "Only accounts from the same Google Workspace that owns the project.",
  "Tipo de projeto":
    "Project type",
  "Um projeto do Google Cloud para várias contas, como família, equipe ou Google Workspace. O BrisaSync mostra o passo a passo.":
    "One Google Cloud project for several accounts, such as family, team or Google Workspace. BrisaSync walks you through it.",
  "Um projeto do Google só seu, criado em poucos cliques. Autoriza apenas a conta que o criou.":
    "A Google project of your own, created in a few clicks. It authorizes only the account that created it.",
  "Use o JSON de um cliente OAuth do tipo Desktop app. Se o projeto for compartilhado, a conta que você vai conectar precisa estar liberada nele.":
    "Use the JSON of a Desktop app OAuth client. If the project is shared, the account you are connecting must be allowed in it.",
  "Conectar Google Drive": "Connect Google Drive",
  "O Google exige que cada instalação use um projeto OAuth próprio. Escolha como configurar o seu:":
    "Google requires each installation to use its own OAuth project. Choose how to set yours up:",
  "Conexão pessoal": "Personal connection",
  "Recomendado": "Recommended",
  "Continuar": "Continue",
  "Credenciais OAuth (arquivo JSON)": "OAuth credentials (JSON file)",
  "Criar projeto pessoal e baixar credenciais": "Create personal project and download credentials",
  "Passo 1:": "Step 1:",
  "Importado": "Imported",
  "ou": "or",
  "A Google Drive API precisa estar habilitada no projeto para que o BrisaSync possa sincronizar.":
    "The Google Drive API must be enabled in the project for BrisaSync to sync.",
  "Abrir Console do Google": "Open Google Console",
  "Autorizar conta": "Authorize account",
  "Autorizar no navegador": "Authorize in browser",
  "Escolha a conta Google que quer sincronizar.": "Choose the Google account you want to sync.",
  "Escolha a mesma conta Google que criou o projeto pessoal.":
    "Choose the same Google account that created the personal project.",
  "Usar outro projeto": "Use another project",
  "Política de privacidade:": "Privacy policy:",
  "O BrisaSync vai abrir o navegador para você autorizar o acesso ao Google Drive.":
    "BrisaSync will open the browser for you to authorize access to Google Drive.",
  "Sua senha do Google nunca é informada ao BrisaSync.":
    "Your Google password is never shared with BrisaSync.",
  "Voltar": "Back",
  "Importar arquivo JSON": "Import JSON file",
  "Importar credenciais": "Import credentials",
  "Importar outro arquivo": "Import another file",
  "Habilitar a Google Drive API": "Enable the Google Drive API",
  "As novas contas do Google Drive usam o projeto escolhido no assistente de conexão, e cada conta já conectada continua com o projeto com que foi autorizada. Estes campos não mudam as contas existentes.":
    "New Google Drive accounts use the project chosen in the connection wizard, and each connected account keeps the project it was authorized with. These fields don't change existing accounts.",
  "Adicionar e ver antes": "Add and preview",
  "“Adicionar e ver antes” mostra o que seria copiado, sem mexer em nenhum arquivo.":
    "“Add and preview” shows what would be copied, without touching any file.",
  "Ver o que vai mudar": "See what will change",
  "O que vai mudar em {pasta}": "What will change in {pasta}",
  "Na fila.": "Queued.",
  "Comparando os dois lados. Nenhum arquivo é alterado.":
    "Comparing both sides. No file is changed.",
  "Não foi possível fazer a prévia": "Could not make the preview",
  "Prévia feita às {hora}. Nenhum arquivo foi alterado. O que mudar até a sincronização pode mudar esta lista.":
    "Preview made at {hora}. No file was changed. Anything that changes before the sync may change this list.",
  "Os dois lados serão juntados: o que falta em um é copiado do outro, e nada será apagado. Se um arquivo for diferente, fica a versão mais nova e a outra vai para a lixeira.":
    "Both sides will be merged: what is missing on one is copied from the other, and nothing will be deleted. If a file differs, the newest version stays and the other goes to the trash.",
  "São muitas exclusões de uma vez. A sincronização vai parar antes de mudar qualquer coisa e pedir a sua confirmação.":
    "That is many deletions at once. The sync will stop before changing anything and ask for your confirmation.",
  "Todos os arquivos de um dos lados mudaram de uma vez. A sincronização vai parar antes de mudar qualquer coisa e pedir a sua confirmação.":
    "All files on one side changed at once. The sync will stop before changing anything and ask for your confirmation.",
  "Para decidir, feche e toque no aviso da pasta.":
    "To decide, close this and tap the folder's notice.",
  "Nada a mudar: os dois lados estão iguais.": "Nothing to change: both sides are the same.",
  "{n} arquivo vai para a nuvem": "{n} file goes to the cloud",
  "{n} arquivos vão para a nuvem": "{n} files go to the cloud",
  "{n} arquivo vem para este computador": "{n} file comes to this computer",
  "{n} arquivos vêm para este computador": "{n} files come to this computer",
  "{n} arquivo será apagado deste computador": "{n} file will be deleted from this computer",
  "{n} arquivos serão apagados deste computador": "{n} files will be deleted from this computer",
  "{n} arquivo será apagado da nuvem": "{n} file will be deleted from the cloud",
  "{n} arquivos serão apagados da nuvem": "{n} files will be deleted from the cloud",
  "{n} arquivo mudou nos dois lados: as duas versões ficam":
    "{n} file changed on both sides: both versions are kept",
  "{n} arquivos mudaram nos dois lados: as duas versões ficam":
    "{n} files changed on both sides: both versions are kept",
  "e mais {n}": "and {n} more",
  "A lista não está completa: só as exclusões aparecem aqui.":
    "The list is not complete: only the deletions are shown here.",
  "A lista não está completa: faltam as cópias. Nenhuma exclusão foi encontrada.":
    "The list is not complete: the copies are missing. No deletions were found.",
  "Pasta adicionada, mas desativada. Ative em Pastas quando quiser.":
    "Folder added, but turned off. Turn it on in Folders whenever you like.",
  "Deixar desativada": "Leave it off",
  "Remover pasta": "Remove folder",
  // ---- pastas de backup --------------------------------------------------
  "O que fazer com esta pasta": "What to do with this folder",
  "Dois sentidos": "Two-way",
  "Os dois lados ficam iguais: o que muda ou é apagado em um também muda no outro.":
    "Both sides stay identical: what changes or is deleted on one also changes on the other.",
  "Backup do computador na nuvem": "Back up the computer to the cloud",
  "O que você apagar no computador continua na nuvem.":
    "What you delete on the computer stays in the cloud.",
  "Backup na nuvem": "Backup in the cloud",
  "Backup da nuvem no computador": "Back up the cloud to the computer",
  "O que for apagado na nuvem continua no computador.":
    "What is deleted in the cloud stays on the computer.",
  "Backup no computador": "Backup on the computer",
  "Modo desconhecido": "Unknown mode",
  "Esta escolha não muda depois. Para trocar, remova a pasta e adicione de novo.":
    "This choice can't be changed later. To switch, remove the folder and add it again.",
  "Se você editar a cópia, a versão original volta na próxima vez. A sua fica na lixeira por 30 dias.":
    "If you edit the copy, the original version comes back next time. Yours stays in the trash for 30 days.",
  "Cada versão substituída ocupa espaço na lixeira por 30 dias. Arquivos grandes que mudam sempre (caixa de e-mail, banco de dados) podem ocupar bastante.":
    "Each replaced version takes up space in the trash for 30 days. Large files that change all the time (mailbox, database) can take up a lot.",
  "Pasta de origem vazia": "Source folder is empty",
  "O backup não foi alterado. Confira a pasta (se for um disco externo, conecte-o) e tente de novo.":
    "The backup was not changed. Check the folder (if it is an external disk, plug it in) and try again.",
  "Se ela está vazia de propósito, pode continuar: nada é apagado do backup. O aviso só volta se ela receber arquivos e ficar vazia de novo.":
    "If it is empty on purpose, you can go ahead: nothing is deleted from the backup. The notice only comes back if it gets files and is empty again.",
  "Confira a pasta do backup": "Check the backup folder",
  "Uma pasta no lugar errado": "A folder in the wrong place",
  "Tire a pasta .brisasync-backup de lá e tente de novo.":
    "Move the .brisasync-backup folder away and try again.",
  "Nada foi gravado nela. Se for um disco externo, conecte-o e tente de novo.":
    "Nothing was written to it. If it is an external disk, plug it in and try again.",
  "Se é esta mesmo a pasta, pode continuar: o BrisaSync passa a usá-la e baixa o que faltar.":
    "If this is the right folder, you can go ahead: BrisaSync starts using it and downloads what is missing.",
  "Arquivo não copiado": "File not copied",
  "Confira o arquivo e tente de novo.": "Check the file and try again.",
  "Confira a permissão das pastas da origem e tente de novo.":
    "Check the permission of the source folders and try again.",
  "Esperando a cópia anterior": "Waiting for the previous copy",
  "Uma cópia da última vez que o BrisaSync abriu pode ainda estar em andamento. O backup espera ela terminar. Se houver outro BrisaSync aberto, feche-o.":
    "A copy from the last time BrisaSync was open may still be running. The backup waits for it to finish. If another BrisaSync is open, close it.",
  "O backup parou no meio": "Backup stopped midway",
  "Algumas versões ainda estão na lixeira e voltam antes do próximo backup. Confira a internet e tente de novo. Se continuar, remova a pasta e adicione de novo.":
    "Some versions are still in the trash and will be put back before the next backup. Check your internet and try again. If it keeps happening, remove the folder and add it again.",
  "Para decidir, abra Pastas.": "To decide, open Folders.",
  "Fazer o backup mesmo assim": "Back up anyway",
  "Fazer o backup de {pasta} mesmo assim?": "Back up {pasta} anyway?",
  "{erro} — Decidir sobre o backup de {pasta}": "{erro} — Decide about the backup of {pasta}",
  "Fazer backup agora": "Back up now",
  "Fazer backup de {pasta}": "Back up {pasta}",
  "fazendo backup": "backing up",
  "primeiro backup": "first backup",
  "removendo…": "removing…",
  "Pode levar até um minuto, se um backup parou no meio.":
    "It can take up to a minute if a backup stopped midway.",
  "Nas pastas de backup, nada é apagado na cópia.":
    "In backup folders, nothing is deleted from the copy.",
  "Nada é apagado, nem no computador nem na nuvem. O BrisaSync só deixa de fazer o backup desta pasta.":
    "Nothing is deleted, neither on the computer nor in the cloud. BrisaSync just stops backing up this folder.",
  "Seleção salva. Vale a partir do próximo backup.":
    "Selection saved. It applies from the next backup.",
  "Desmarque as subpastas que não devem entrar no backup.":
    "Uncheck the subfolders that should not be backed up.",
  "Pasta adicionada. Fazendo o primeiro backup…": "Folder added. Making the first backup…",
  "Backup iniciado.": "Backup started.",
  "Prévia feita às {hora}. Nenhum arquivo foi alterado. O que mudar até o backup pode mudar esta lista.":
    "Preview made at {hora}. No file was changed. Anything that changes before the backup may change this list.",
  "Nada é apagado no backup. O que for substituído fica na lixeira por 30 dias.":
    "Nothing is deleted from the backup. Whatever is replaced stays in the trash for 30 days.",
  "Nada a copiar: o backup está em dia.": "Nothing to copy: the backup is up to date.",
  "Exportar e importar": "Export and import",
  "Exportar configurações": "Export settings",
  "Importar configurações": "Import settings",
  "Exportar": "Export",
  "Importar": "Import",
  "Importando…": "Importing…",
  "Salva ajustes, regras e pastas em um arquivo. Senhas e acessos das contas não vão no arquivo.":
    "Saves settings, rules and folders to a file. Passwords and account access are not in the file.",
  "Conecte as contas antes de importar. Você confere tudo antes, e as pastas entram desativadas.":
    "Connect your accounts before importing. You review everything first, and folders come in turned off.",
  "Configurações salvas em {caminho}": "Settings saved to {caminho}",
  "Nenhuma pasta que já está aqui é alterada. As pastas entram desativadas: ligue cada uma em Pastas quando quiser. Senhas e acessos das contas não vêm no arquivo.":
    "No folder already here is changed. Folders come in turned off: turn each one on in Folders whenever you want. Passwords and account access are not in the file.",
  "Nada a importar: não há nada novo neste arquivo para este computador.":
    "Nothing to import: this file has nothing new for this computer.",
  "Adicionar 1 pasta, desativada": "Add 1 folder, turned off",
  "Adicionar {n} pastas, desativadas": "Add {n} folders, turned off",
  "Trocar 1 ajuste deste computador": "Change 1 setting on this computer",
  "Trocar {n} ajustes deste computador": "Change {n} settings on this computer",
  "Acrescentar 1 regra de ignorar": "Add 1 ignore rule",
  "Acrescentar {n} regras de ignorar": "Add {n} ignore rules",
  "As regras que já existem continuam. Valem para todas as pastas: na próxima sincronização, cada uma confere tudo de novo — pode demorar mais que o normal.":
    "Existing rules stay. They apply to every folder: on the next sync, each one checks everything again — it may take longer than usual.",
  "1 pasta fica de fora": "1 folder is left out",
  "{n} pastas ficam de fora": "{n} folders are left out",
  "Ajustes que ficam como estão": "Settings that stay as they are",
  "O valor do arquivo não serve aqui, ou apagaria uma senha deste computador.":
    "The value in the file does not work here, or it would erase a password on this computer.",
  "Regras que ficam de fora": "Rules left out",
  "O BrisaSync não conseguiu conferir estas regras. Se precisar, adicione-as em Sincronização.":
    "BrisaSync could not check these rules. If you need them, add them under Sync.",
  "Importado: {itens}.": "Imported: {itens}.",
  "Importado: {itens}. O resto não pôde ser gravado: {erro}":
    "Imported: {itens}. The rest could not be saved: {erro}",
  "1 ajuste": "1 setting",
  "{n} ajustes": "{n} settings",
  "1 regra": "1 rule",
  "{n} regras": "{n} rules",
  "{n} arquivos": "{n} files",
  "{n} min": "{n} min",
  "ligado": "on",
  "desligado": "off",
  "sem limite": "no limit",
  "Pastas importadas": "Folders imported",
  "Esta regra pode impedir a sincronização de todas as pastas. Apague-a: {regras}":
    "This rule may keep every folder from syncing. Delete it: {regras}",
  "Cada uma destas regras pode impedir a sincronização de todas as pastas. Apague-as: {regras}":
    "Each of these rules may keep every folder from syncing. Delete them: {regras}",
  "1 subpasta de fora: {nomes}": "1 subfolder left out: {nomes}",
  "{n} subpastas de fora: {nomes}": "{n} subfolders left out: {nomes}",
  "Intervalo próprio: {n} min": "Own interval: {n} min",
  // Cópia entre nuvens
  "{nomes} e mais {n}": "{nomes} and {n} more",
  "{pasta} espera a cópia terminar para sincronizar.":
    "{pasta} waits for the copy to finish before syncing.",
  "{pastas} esperam a cópia terminar para sincronizar.":
    "{pastas} wait for the copy to finish before syncing.",
  "A conferência final não foi feita.": "The final check was not done.",
  "A cópia parou antes do fim": "The copy stopped before the end",
  "Andamento da cópia": "Copy progress",
  "Cancelando…": "Canceling…",
  "Conferindo o que chegou…": "Checking what arrived…",
  "Conta de destino": "Destination account",
  "Cópia cancelada": "Copy canceled",
  "Cópia concluída": "Copy finished",
  "Cópia concluída com falhas": "Copy finished with failures",
  "Cópia concluída com diferenças": "Copy finished with differences",
  "Cópia entre nuvens": "Copy between clouds",
  "Copiando “{nome}”": "Copying “{nome}”",
  "Copiar “{nome}” para outra nuvem": "Copy “{nome}” to another cloud",
  "Copiar {nome} para outra nuvem": "Copy {nome} to another cloud",
  "Copiar para outra nuvem": "Copy to another cloud",
  "Documentos, planilhas e apresentações do Google viram arquivos do Office.":
    "Google Docs, Sheets and Slides become Office files.",
  "Enviando: {feito}": "Sending: {feito}",
  "Enviando: {feito} de {total}": "Sending: {feito} of {total}",
  "Espere a cópia entre nuvens em andamento terminar":
    "Wait for the current copy between clouds to finish",
  "Há uma cópia entre nuvens em andamento. Se o app for encerrado agora, ela para e não continua sozinha; repetir a cópia completa o que faltar.":
    "A copy between clouds is in progress. If the app quits now, it stops and does not resume on its own; repeating the copy completes what is missing.",
  "Nada é apagado nem substituído: o que já existe no destino fica como está. Pastas vazias não são copiadas.":
    "Nothing is deleted or replaced: what already exists at the destination stays as it is. Empty folders are not copied.",
  "Nenhum arquivo copiado.": "No files copied.",
  "O que já tinha sido enviado ficou na lixeira na nuvem da conta de destino, ocupa espaço nela e sai sozinho em 30 dias. Repetir a cópia aproveita o que serve.":
    "What had already been sent was kept in the cloud trash of the destination account. It takes up space there and is removed on its own after 30 days. Repeating the copy reuses what it can.",
  "Os arquivos já foram copiados. Conferindo com a origem…":
    "The files have been copied. Checking them against the source…",
  "Os dados passam por este computador e usam a sua internet. Deixe o app aberto até terminar.":
    "The data goes through this computer and uses your internet. Keep the app open until it finishes.",
  "Pasta de destino": "Destination folder",
  "Pondo no lugar: {n} de {total}": "Putting in place: {n} of {total}",
  "Pular conferência": "Skip check",
  "Vendo o que já existe no destino…": "Looking at what already exists at the destination…",
  "1 arquivo copiado.": "1 file copied.",
  "{n} arquivos copiados.": "{n} files copied.",
  "1 já existia, com o mesmo tamanho.": "1 already existed, with the same size.",
  "{n} já existiam, com o mesmo tamanho.": "{n} already existed, with the same size.",
  "1 já existia, igual.": "1 already existed, identical.",
  "{n} já existiam, iguais.": "{n} already existed, identical.",
  "1 já existia com outro conteúdo e ficou como estava.":
    "1 already existed with different content and was left as it was.",
  "{n} já existiam com outro conteúdo e ficaram como estavam.":
    "{n} already existed with different content and were left as they were.",
  "1 já existia e não dá para saber se é igual; ficou como estava.":
    "1 already existed and there is no way to tell if it is identical; it was left as it was.",
  "{n} já existiam e não dá para saber se são iguais; ficaram como estavam.":
    "{n} already existed and there is no way to tell if they are identical; they were left as they were.",
  "1 não foi copiado porque apareceu um arquivo com o mesmo nome durante a cópia.":
    "1 was not copied because a file with the same name appeared during the copy.",
  "{n} não foram copiados porque apareceram arquivos com o mesmo nome durante a cópia.":
    "{n} were not copied because files with the same names appeared during the copy.",
  "1 não foi copiado.": "1 was not copied.",
  "{n} não foram copiados.": "{n} were not copied.",
  "Na conferência, 1 está diferente da origem ou falta no destino.":
    "In the check, 1 differs from the source or is missing at the destination.",
  "Na conferência, {n} estão diferentes da origem ou faltam no destino.":
    "In the check, {n} differ from the source or are missing at the destination.",
  "Na conferência, 1 confere pelo tamanho. Estas nuvens não permitem comparar o conteúdo.":
    "In the check, 1 matches by size. These clouds do not allow comparing the content.",
  "Na conferência, {n} conferem pelo tamanho. Estas nuvens não permitem comparar o conteúdo.":
    "In the check, {n} match by size. These clouds do not allow comparing the content.",
  "Na conferência, 1 está igual à origem.": "In the check, 1 is identical to the source.",
  "Na conferência, {n} estão iguais à origem.": "In the check, {n} are identical to the source.",
  "Confira a internet e repita a cópia.": "Check your internet and repeat the copy.",
  "Aguarde alguns minutos e repita a cópia.": "Wait a few minutes and repeat the copy.",
  "Atualize a lista de arquivos e repita a cópia.": "Refresh the file list and repeat the copy.",
  "Muitos arquivos pequenos demoram: vão ao lugar um a um.":
    "Many small files take a while: they are put in place one by one.",
  "Copiando “{nome}”: vendo o que já existe no destino":
    "Copying “{nome}”: looking at what already exists at the destination",
  "Copiando “{nome}”: enviando os arquivos": "Copying “{nome}”: sending the files",
  "Copiando “{nome}”: conferindo o que chegou": "Copying “{nome}”: checking what arrived",
  "Copiando “{nome}”: pondo os arquivos no lugar": "Copying “{nome}”: putting the files in place",
  "Copiando “{nome}”: conferindo com a origem": "Copying “{nome}”: checking against the source",
  "1 não deu para conferir: a nuvem não informa o tamanho ou não deixou ler.":
    "1 could not be checked: the cloud does not report its size or did not allow reading it.",
  "{n} não deu para conferir: a nuvem não informa o tamanho ou não deixou ler.":
    "{n} could not be checked: the cloud does not report their size or did not allow reading them.",
  "A nova tentativa espera a tomada.": "The next attempt is waiting for power.",
  "A nova tentativa espera outra rede.": "The next attempt is waiting for another network.",
  "A nova tentativa espera o horário escolhido nos Ajustes.":
    "The next attempt is waiting for the hours chosen in Settings.",
};

export type ChaveDeTraducao = keyof typeof EN;
export { EN as DICIONARIO_EN };
