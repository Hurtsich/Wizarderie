import type { FigureDef } from './types';

/** The figures of the guide. A page names one by its id in a ```` ```figure ```` block. */
export const FIGURES: Record<string, FigureDef> = {
  'index-schema': {
    kind: 'schema',
    title: ['One machine, one server', 'Une machine, un serveur'],
    boxes: [
      { label: ['You', 'Vous'], note: ['decide, answer, validate', 'décidez, répondez, validez'] },
      { label: ['The lead', 'Le lead'], note: ['your interactive session, on the host', 'votre session interactive, sur la machine'] },
      {
        label: ['wzdr server, 127.0.0.1', 'Serveur wzdr, 127.0.0.1'],
        focus: true,
        items: [
          { label: ['Board', 'Tableau'], note: ['cards, comments, requests', 'cartes, commentaires, demandes'] },
          { label: ['Dispatcher', 'Dispatcher'], note: ['starts the runs', 'lance les exécutions'] },
          { label: ['Merge queue', 'File de fusion'], note: ['the only way to your branch', 'seul chemin vers votre branche'] },
        ],
      },
      { label: ['Headless agents', 'Agents sans écran'], note: ['one sandbox and one worktree per card', 'un bac à sable et un worktree par carte'] },
      { label: ['Your repository', 'Votre dépôt'], note: ['main branch', 'branche principale'] },
    ],
  },
  'index-graph': {
    kind: 'sequence',
    title: ['From an idea to your branch', 'D’une idée à votre branche'],
    actors: [['You', 'Vous'], ['wzdr', 'wzdr'], ['Agents', 'Agents']],
    messages: [
      [0, 1, ['a card in todo', 'une carte dans todo']],
      [1, 2, ['starts a run', 'lance une exécution']],
      [2, 1, ['commits, asks for review', 'commite, demande relecture']],
      [1, 2, ['starts a reviewer', 'lance un relecteur']],
      [2, 1, ['approve', 'approve']],
      [0, 1, ['validate', 'valide']],
      [1, 1, ['merges', 'fusionne']],
    ],
  },
  'install-schema': {
    kind: 'schema',
    title: ['What you install, and where', 'Ce qu’on installe, et où'],
    boxes: [
      { label: ['Tools', 'Outils'], note: ['rustup, Node 24, git, bwrap', 'rustup, Node 24, git, bwrap'] },
      { label: ['Harness CLI', 'Harnais'], note: ['claude-code, hermes or agy', 'claude-code, hermes ou agy'] },
      { label: ['wzdr', 'wzdr'], note: ['one program, in ~/.cargo/bin', 'un programme, dans ~/.cargo/bin'], focus: true },
      { label: ['<home>', '<home>'], note: ['board, config, logins', 'tableau, configuration, connexions'] },
      { label: ['Your repository', 'Votre dépôt'], note: ['registered as a project', 'enregistré comme projet'] },
    ],
  },
  'install-graph': {
    kind: 'flow',
    title: ['Your first card', 'Votre première carte'],
    nodes: {
      create: ['card create … todo', 'card create … todo'],
      run: ['in_progress: the agent works', 'in_progress : l’agent travaille'],
      review: ['review: another role reads', 'review : un autre rôle lit'],
      ok: ['approved', 'approuvée'],
      done: ['done: you validate', 'done : vous validez'],
      main: ['merged into main', 'fusionnée dans main'],
    },
    edges: [
      ['create', 'run', ['dispatcher', 'dispatcher']],
      ['run', 'review', ['commits', 'commits']],
      ['review', 'ok', ['approve', 'approve']],
      ['ok', 'done', ['card move 1 done', 'card move 1 done']],
      ['done', 'main', ['merge queue', 'file de fusion']],
      ['review', 'run', ['changes', 'changes']],
    ],
  },
  'concepts-schema': {
    kind: 'schema',
    title: ['Who holds what', 'Qui tient quoi'],
    boxes: [
      { label: ['Project', 'Projet'], note: ['one repository or several', 'un ou plusieurs dépôts'], focus: true, items: [
        { label: ['Card', 'Carte'], note: ['plan, assignee, reviewer, priority', 'plan, responsable, relecteur, priorité'], items: [
          { label: ['Comments', 'Commentaires'] },
          { label: ['Sub-cards', 'Sous-cartes'] },
          { label: ['Runs', 'Exécutions'] },
          { label: ['Branch card/<id>', 'Branche card/<id>'] },
        ] },
      ] },
      { label: ['Lead', 'Lead'], note: ['writes and follows the cards', 'écrit et suit les cartes'] },
      { label: ['You', 'Vous'], note: ['validate', 'validez'] },
    ],
  },
  'concepts-graph': {
    kind: 'flow',
    title: ['The states of a card', 'Les états d’une carte'],
    nodes: {
      backlog: ['backlog', 'backlog'],
      todo: ['todo', 'todo'],
      progress: ['in_progress', 'in_progress'],
      review: ['review', 'review'],
      done: ['done', 'done'],
      merged: ['merged', 'fusionnée'],
    },
    edges: [
      ['backlog', 'todo', ['you or the lead', 'vous ou le lead']],
      ['todo', 'progress', ['a run starts', 'une exécution démarre']],
      ['progress', 'review', ['work handed over', 'travail remis']],
      ['review', 'done', ['validated', 'validée']],
      ['done', 'merged', ['merge queue', 'file de fusion']],
      ['review', 'progress', ['changes', 'changes']],
      ['done', 'progress', ['merge failed', 'fusion en échec']],
    ],
  },
  'roles-schema': {
    kind: 'schema',
    title: ['Roles by duty', 'Les rôles par devoir'],
    boxes: [
      { label: ['Work', 'Travail'], items: [
        { label: ['worker', 'worker'], note: ['2 instances', '2 instances'] },
        { label: ['researcher', 'researcher'], note: ['1 instance', '1 instance'] },
      ] },
      { label: ['Review', 'Relecture'], items: [{ label: ['qc', 'qc'], note: ['2 instances', '2 instances'] }] },
      { label: ['A role is', 'Un rôle, c’est'], focus: true, items: [
        { label: ['Harness, model', 'Harnais, modèle'] },
        { label: ['Prompt, skills', 'Prompt, compétences'] },
        { label: ['Network, sandbox', 'Réseau, bac à sable'] },
      ] },
    ],
  },
  'roles-graph': {
    kind: 'sequence',
    title: ['Work, review, validation', 'Travail, relecture, validation'],
    actors: [['Worker', 'Worker'], ['Board', 'Tableau'], ['Reviewer', 'Relecteur'], ['You', 'Vous']],
    messages: [
      [0, 1, ['review', 'review']],
      [1, 2, ['reads the commit', 'lit le commit']],
      [2, 1, ['changes', 'changes']],
      [1, 0, ['back to work', 'retour au travail']],
      [0, 1, ['review again', 'à relire']],
      [2, 1, ['approve', 'approve']],
      [3, 1, ['done', 'done']],
    ],
  },
  'runs-schema': {
    kind: 'schema',
    title: ['What a run sees', 'Ce que voit une exécution'],
    boxes: [
      { label: ['Sandbox', 'Bac à sable'], focus: true, items: [
        { label: ['Worktree', 'Worktree'], note: ['read and write', 'lecture et écriture'] },
        { label: ['Repository', 'Dépôt'], note: ['read only, .env masked', 'lecture seule, .env masqués'] },
        { label: ['Context', 'Contexte'], note: ['card, spec, skills', 'carte, cahier des charges, compétences'] },
        { label: ['Its token', 'Son jeton'], note: ['this card only', 'cette carte seulement'] },
        { label: ['Harness', 'Harnais'], note: ['its own login', 'sa propre connexion'] },
      ] },
      { label: ['Outside', 'Dehors'], note: ['your home, other projects, your token', 'votre dossier, les autres projets, votre jeton'] },
    ],
  },
  'runs-graph': {
    kind: 'flow',
    title: ['The life of a run', 'La vie d’une exécution'],
    nodes: {
      wait: ['card asks for a run', 'la carte demande une exécution'],
      gate: ['gates: caps, harness, sandbox', 'portes : plafonds, harnais, bac à sable'],
      run: ['running', 'en cours'],
      end: ['ended, with a cause', 'fini, avec une cause'],
    },
    edges: [
      ['wait', 'gate'],
      ['gate', 'run', ['all open', 'toutes ouvertes']],
      ['run', 'end', ['delivered, asked, failed, stopped', 'livré, demande, échec, arrêt']],
      ['end', 'wait', ['retry or relaunch', 'nouvel essai ou relance']],
    ],
  },
  'asking-schema': {
    kind: 'schema',
    title: ['What waits on Home', 'Ce qui attend sur l’accueil'],
    boxes: [
      { label: ['Requests', 'Demandes'], note: ['decision, trial, validation', 'décision, essai, validation'] },
      { label: ['Gestures', 'Gestes'], note: ['a card for you', 'une carte pour vous'] },
      { label: ['Cards', 'Cartes'], note: ['to validate, review, relaunch', 'à valider, relire, relancer'] },
      { label: ['Mentions', 'Mentions'], note: ['@user in a comment', '@user dans un commentaire'] },
      { label: ['Notes, sessions, logbook', 'Notes, sessions, journal'], note: ['to read, nothing counted', 'à lire, rien de compté'] },
    ],
  },
  'asking-graph': {
    kind: 'sequence',
    title: ['A question and its answer', 'Une question et sa réponse'],
    actors: [['Agent', 'Agent'], ['Board', 'Tableau'], ['You', 'Vous']],
    messages: [
      [0, 1, ['request ask --freeze', 'request ask --freeze']],
      [0, 0, ['ends its turn', 'finit son tour']],
      [1, 2, ['shown on Home', 'affichée sur l’accueil']],
      [2, 1, ['request answer', 'request answer']],
      [1, 0, ['thaws, new run', 'dégel, nouvelle exécution']],
      [0, 1, ['request applied', 'request applied']],
    ],
  },
  'merge-schema': {
    kind: 'schema',
    title: ['Folders of a repository', 'Les dossiers d’un dépôt'],
    boxes: [
      { label: ['Your checkout', 'Votre copie'], note: ['main branch: moved by the queue only', 'branche principale : déplacée par la file seule'] },
      { label: ['.worktrees/card-1', '.worktrees/card-1'], note: ['branch card/1', 'branche card/1'], focus: true },
      { label: ['.worktrees/card-2', '.worktrees/card-2'], note: ['branch card/2', 'branche card/2'] },
      { label: ['Merge worktree', 'Worktree de fusion'], note: ['rebase and check', 'rebase et vérification'] },
    ],
  },
  'merge-graph': {
    kind: 'flow',
    title: ['A local merge', 'Une fusion locale'],
    nodes: {
      done: ['card done', 'carte done'],
      rebase: ['rebase onto main', 'rebase sur main'],
      check: ['check command, in a sandbox', 'vérification, en bac à sable'],
      ff: ['main moves forward', 'main avance'],
      clean: ['worktree and branch removed', 'worktree et branche supprimés'],
      back: ['back to in_progress', 'retour en in_progress'],
    },
    edges: [
      ['done', 'rebase'],
      ['rebase', 'check', ['no conflict', 'sans conflit']],
      ['check', 'ff', ['passes', 'réussie']],
      ['ff', 'clean', ['all seen committed', 'tout est commité']],
      ['rebase', 'back', ['conflict', 'conflit']],
      ['check', 'back', ['fails', 'en échec']],
    ],
  },
  'projects-schema': {
    kind: 'schema',
    title: ['What a project holds', 'Ce que porte un projet'],
    boxes: [
      { label: ['Project', 'Projet'], focus: true, items: [
        { label: ['Repositories', 'Dépôts'], note: ['its own, and others', 'le sien, et d’autres'] },
        { label: ['Lane of cards', 'Couloir de cartes'] },
        { label: ['Specification', 'Cahier des charges'], note: ['versioned', 'versionné'] },
        { label: ['Deliverables', 'Livrables'], note: ['finals only', 'les versions finales'] },
        { label: ['Links', 'Liens'], note: ['builds on another', 's’appuie sur un autre'] },
      ] },
    ],
  },
  'projects-graph': {
    kind: 'sequence',
    title: ['Two edits of one specification', 'Deux écritures du même cahier'],
    actors: [['You', 'Vous'], ['Board', 'Tableau'], ['Lead', 'Lead']],
    messages: [
      [0, 1, ['reads version 1', 'lit la version 1']],
      [2, 1, ['reads version 1', 'lit la version 1']],
      [2, 1, ['saves from 1: version 2', 'écrit depuis 1 : version 2']],
      [0, 1, ['saves from 1', 'écrit depuis 1']],
      [1, 0, ['refused: carry it over', 'refusé : reportez']],
    ],
  },
  'screens-schema': {
    kind: 'schema',
    title: ['The screens', 'Les écrans'],
    boxes: [
      { label: ['Every day', 'Chaque jour'], items: [
        { label: ['Home', 'Accueil'], note: ['what waits', 'ce qui attend'], focus: true },
        { label: ['Board', 'Tableau'], note: ['cards, card panel', 'cartes, fiche'] },
        { label: ['Mine', 'Mes cartes'] },
        { label: ['Request', 'Demande'] },
      ] },
      { label: ['The work', 'Le travail'], items: [
        { label: ['Projects', 'Projets'] },
        { label: ['Deliverables', 'Livrables'] },
        { label: ['Lead', 'Lead'], note: ['terminal', 'terminal'] },
      ] },
      { label: ['Running it', 'L’exploitation'], items: [
        { label: ['Settings', 'Paramètres'], note: ['9 pages', '9 pages'] },
        { label: ['Docs', 'Docs'] },
      ] },
    ],
  },
  'screens-graph': {
    kind: 'flow',
    title: ['A usual visit', 'Une visite ordinaire'],
    nodes: {
      home: ['Home', 'Accueil'],
      card: ['card panel', 'fiche de la carte'],
      read: ['changes and runs', 'changements et exécutions'],
      decide: ['validate or ask for changes', 'valider ou demander des changements'],
    },
    edges: [
      ['home', 'card', ['click what waits', 'clic sur l’attente']],
      ['card', 'read'],
      ['read', 'decide'],
      ['decide', 'home', ['next one', 'la suivante']],
    ],
  },
  'commands-schema': {
    kind: 'schema',
    title: ['Families of commands', 'Les familles de commandes'],
    boxes: [
      { label: ['Server', 'Serveur'], note: ['serve, setup, doctor, backup', 'serve, setup, doctor, backup'] },
      { label: ['Board', 'Tableau'], note: ['card, board, why, deliver', 'card, board, why, deliver'], focus: true },
      { label: ['Asking', 'Demandes'], note: ['request, gesture, note', 'request, gesture, note'] },
      { label: ['Runs and lead', 'Exécutions et lead'], note: ['run, wait, inbox, lead', 'run, wait, inbox, lead'] },
      { label: ['Administration', 'Administration'], note: ['project, role, setting, harness, ops', 'project, role, setting, harness, ops'] },
    ],
  },
  'commands-graph': {
    kind: 'sequence',
    title: ['One command, one request', 'Une commande, une requête'],
    actors: [['wzdr', 'wzdr'], ['Server', 'Serveur'], ['Database', 'Base']],
    messages: [
      [0, 1, ['request with a token', 'requête avec un jeton']],
      [1, 1, ['checks who may', 'vérifie qui peut']],
      [1, 2, ['change and event', 'changement et événement']],
      [1, 0, ['answer or refusal', 'réponse ou refus']],
    ],
  },
  'ops-schema': {
    kind: 'schema',
    title: ['The settings pages', 'Les pages de paramètres'],
    boxes: [
      { label: ['To change', 'Pour changer'], items: [
        { label: ['General', 'Général'] },
        { label: ['Roles', 'Rôles'] },
        { label: ['Harnesses', 'Harnais'] },
        { label: ['Configuration', 'Configuration'], note: ['read only', 'lecture seule'] },
      ] },
      { label: ['To look', 'Pour regarder'], focus: true, items: [
        { label: ['Incidents', 'Incidents'] },
        { label: ['Diagnostic', 'Diagnostic'] },
        { label: ['Consumption', 'Consommation'] },
        { label: ['Performance', 'Performance'] },
        { label: ['Time line', 'Chronologie'] },
      ] },
    ],
  },
  'ops-graph': {
    kind: 'flow',
    title: ['An incident', 'Un incident'],
    nodes: {
      cause: ['a cause holds', 'une cause tient'],
      open: ['incident open, dot on Settings', 'incident ouvert, point sur Paramètres'],
      fix: ['you mend the cause', 'vous réparez la cause'],
      gone: ['incident gone', 'incident disparu'],
    },
    edges: [
      ['cause', 'open', ['computed when read', 'calculé à la lecture']],
      ['open', 'fix', ['login, relaunch, resume', 'connexion, relance, reprise']],
      ['fix', 'gone', ['nothing to dismiss', 'rien à fermer']],
    ],
  },
  'config-schema': {
    kind: 'schema',
    title: ['The home folder', 'Le dossier <home>'],
    boxes: [
      { label: ['<home>', '<home>'], focus: true, items: [
        { label: ['wzdr.db', 'wzdr.db'], note: ['board and settings', 'tableau et réglages'] },
        { label: ['config.toml', 'config.toml'], note: ['port, sandbox, harnesses', 'port, bac à sable, harnais'] },
        { label: ['token, lead.token', 'token, lead.token'] },
        { label: ['harness/', 'harness/'], note: ['logins of the agents', 'connexions des agents'] },
        { label: ['skills/', 'skills/'] },
        { label: ['projects/', 'projects/'], note: ['deliverables', 'livrables'] },
        { label: ['runs/, backups/', 'runs/, backups/'] },
      ] },
    ],
  },
  'config-graph': {
    kind: 'sequence',
    title: ['When a change applies', 'Quand un changement prend effet'],
    actors: [['You', 'Vous'], ['Server', 'Serveur'], ['config.toml', 'config.toml']],
    messages: [
      [0, 1, ['setting set: at once', 'setting set : aussitôt']],
      [0, 2, ['edit the file', 'modifier le fichier']],
      [1, 0, ['“the file changed”', '« le fichier a changé »']],
      [0, 1, ['stop, serve --detach', 'stop, serve --detach']],
      [1, 2, ['reads it', 'le lit']],
    ],
  },
  'harnesses-schema': {
    kind: 'schema',
    title: ['One interface, three adapters', 'Une interface, trois adaptateurs'],
    boxes: [
      { label: ['Engine', 'Moteur'], note: ['launch, message, resume, count', 'lancer, écrire, reprendre, compter'] },
      { label: ['Adapters', 'Adaptateurs'], focus: true, items: [
        { label: ['claude-code', 'claude-code'], note: ['messages on stdin, tokens and cost', 'messages sur stdin, jetons et coût'] },
        { label: ['hermes', 'hermes'], note: ['inbox file, tokens', 'fichier de boîte, jetons'] },
        { label: ['agy', 'agy'], note: ['inbox file, tokens, quotas', 'fichier de boîte, jetons, quotas'] },
      ] },
    ],
  },
  'harnesses-graph': {
    kind: 'sequence',
    title: ['A message to a running agent', 'Un message à un agent au travail'],
    actors: [['You', 'Vous'], ['Server', 'Serveur'], ['Agent', 'Agent']],
    messages: [
      [0, 1, ['run message', 'run message']],
      [1, 2, ['claude-code: stdin', 'claude-code : stdin']],
      [1, 1, ['hermes, agy: inbox file', 'hermes, agy : fichier']],
      [2, 1, ['reads at its next step', 'lit à son prochain pas']],
      [1, 0, ['written or queued', 'écrit ou en file']],
    ],
  },
  'security-schema': {
    kind: 'schema',
    title: ['Three levels of trust', 'Trois niveaux de confiance'],
    boxes: [
      { label: ['You', 'Vous'], note: ['user token, everything', 'jeton user, tout'] },
      { label: ['Lead', 'Lead'], note: ['on the host, lead token', 'sur la machine, jeton lead'] },
      { label: ['Agent in a sandbox', 'Agent en bac à sable'], focus: true, note: ['run token, one card', 'jeton d’exécution, une carte'], items: [
        { label: ['Sees its harness login', 'Voit la connexion du harnais'] },
        { label: ['Network: all or nothing', 'Réseau : tout ou rien'] },
      ] },
    ],
  },
  'security-graph': {
    kind: 'sequence',
    title: ['The life of a run token', 'La vie d’un jeton d’exécution'],
    actors: [['Engine', 'Moteur'], ['Run', 'Exécution'], ['Server', 'Serveur']],
    messages: [
      [0, 1, ['issues it for one card', 'le donne pour une carte']],
      [1, 2, ['acts with it', 'agit avec']],
      [2, 1, ['403 elsewhere', '403 ailleurs']],
      [0, 2, ['run ends: revoked', 'fin d’exécution : révoqué']],
    ],
  },
  'extending-schema': {
    kind: 'schema',
    title: ['What can be extended', 'Ce qu’on peut étendre'],
    boxes: [
      { label: ['On your board', 'Sur votre tableau'], focus: true, items: [
        { label: ['Roles', 'Rôles'] },
        { label: ['Skills', 'Compétences'], note: ['<home>/skills', '<home>/skills'] },
      ] },
      { label: ['In the code', 'Dans le code'], items: [
        { label: ['Harness adapter', 'Adaptateur de harnais'] },
        { label: ['Page of the application', 'Page de l’application'] },
      ] },
    ],
  },
  'extending-graph': {
    kind: 'flow',
    title: ['A skill reaches a run', 'Une compétence arrive à une exécution'],
    nodes: {
      write: ['write SKILL.md', 'écrire SKILL.md'],
      check: ['wzdr skills', 'wzdr skills'],
      prompt: ['listed in the run’s first message', 'listée au premier message'],
      read: ['the agent reads it', 'l’agent la lit'],
    },
    edges: [
      ['write', 'check', ['sizes, header', 'tailles, en-tête']],
      ['check', 'prompt', ['role and duty match', 'rôle et devoir']],
      ['prompt', 'read', ['always, or when its case comes', 'toujours, ou le cas venu']],
    ],
  },
  'upgrade-schema': {
    kind: 'schema',
    title: ['What an upgrade touches', 'Ce que touche une mise à jour'],
    boxes: [
      { label: ['Upgraded for you', 'Mis à jour pour vous'], focus: true, items: [
        { label: ['Database', 'Base'], note: ['copied first', 'copiée d’abord'] },
        { label: ['config.toml', 'config.toml'], note: ['old kept', 'ancien gardé'] },
        { label: ['Skills', 'Compétences'], note: ['yours kept', 'les vôtres gardées'] },
      ] },
      { label: ['Left to you', 'À vous'], items: [
        { label: ['Desktop application', 'Application de bureau'] },
        { label: ['Harnesses and logins', 'Harnais et connexions'] },
      ] },
    ],
  },
  'upgrade-graph': {
    kind: 'flow',
    title: ['A new version', 'Une nouvelle version'],
    nodes: {
      stop: ['wzdr stop', 'wzdr stop'],
      replace: ['replace the program', 'remplacer le programme'],
      start: ['wzdr serve --detach', 'wzdr serve --detach'],
      migrate: ['backup, then migrations', 'sauvegarde, puis migrations'],
      back: ['stop, restore, old program', 'stop, restore, ancien programme'],
    },
    edges: [
      ['stop', 'replace'],
      ['replace', 'start'],
      ['start', 'migrate'],
      ['migrate', 'back', ['to go back', 'pour revenir']],
    ],
  },
};
