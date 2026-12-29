// Textos da proposta m24 (ejetar), como entrariam em locales/*.toml. Os que já
// existem hoje para o segundo cartão ficam como estão (nota "existe").
'use strict';
module.exports = [
  ['settings.games_card', 'Cartões e pendrives', 'Cards and USB drives', 'hoje "Cartões" / "Cards"'],
  ['settings.card_usb', 'Pendrive ({label})', 'USB drive ({label})', 'sem rótulo: "Pendrive" / "USB drive" (arquivos.storage_usb)'],
  ['settings.eject_link', 'Ejetar ›', 'Eject ›', 'existe'],
  ['settings.eject_usb_question', 'Ejetar o pendrive?', 'Eject the USB drive?', ''],
  ['settings.eject_usb_explain', '{label} · {size}. Os arquivos dele saem de Arquivos e do acesso pelo computador até você ligá-lo de novo.', '{label} · {size}. Its files leave Files and computer access until you plug it in again.', ''],
  ['settings.eject_question', 'Ejetar o segundo cartão?', 'Eject the second card?', 'existe'],
  ['settings.ejecting_usb', 'Ejetando o pendrive…', 'Ejecting the USB drive…', 'hoje o segundo cartão: settings.ejecting'],
  ['settings.ejecting_detail', 'Terminando de gravar. Não tire ainda.', 'Finishing writing. Don’t remove it yet.', 'vale para os dois'],
  ['settings.eject_usb_done', 'Pode remover o pendrive {label}.', 'You can remove the USB drive {label} now.', 'hoje o segundo cartão: settings.eject_done'],
  ['settings.eject_busy_title', 'O pendrive está em uso', 'The USB drive is in use', '"O cartão está em uso" / "The card is in use" para o segundo cartão'],
  ['settings.eject_busy_player', 'O Archer Player está tocando uma música dele. Pare a música e tente de novo.', 'Archer Player is playing a song from it. Stop it and try again.', 'quando o uso é conhecido'],
  ['settings.eject_busy_share', 'O computador está com uma pasta dele aberta. Feche e tente de novo.', 'A computer has one of its folders open. Close it and try again.', 'acesso pela rede (Samba)'],
  ['settings.eject_busy', 'Feche o que o estiver usando e tente de novo.', 'Close whatever is using it and try again.', 'genérico; hoje já existe com "O cartão está em uso."'],
  ['start.eject', 'Ejetar', 'Eject', 'atalho do menu Start (ícone), só com algo removível'],
  ['start.eject_usb', 'Ejetar pendrive', 'Eject USB drive', 'rótulo do atalho; sublinha: rótulo · tamanho'],
  ['start.eject_card', 'Ejetar segundo cartão', 'Eject second card', ''],
  ['start.eject_which', 'Ejetar o quê?', 'Eject which?', 'com os dois ligados'],
];
