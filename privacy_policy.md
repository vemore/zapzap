# ZapZap — Politique de confidentialité / Privacy Policy

**Last Updated / Dernière mise à jour :** 2026-12-10

This page is served at <https://zapzap.vemore.fr.eu.org/privacy>. It is written in
French first, then in English; both say the same thing.

---

## Français

ZapZap est un jeu de cartes multijoueur : l'application Android et l'application web
(<https://zapzap.vemore.fr.eu.org/app/>, où mène aussi
<https://zapzap.vemore.fr.eu.org/>). Elles parlent toutes deux au même serveur,
exploité par le développeur de ZapZap.

### Ce que ZapZap enregistre

- **Ton compte** : ton pseudo, l'empreinte de ton mot de passe (bcrypt — le mot de passe
  lui-même n'est jamais enregistré), la date de création du compte, la date de ta dernière
  connexion et ton temps de jeu cumulé.
- **Si tu te connectes avec Google** : ton identifiant Google et ton adresse e-mail, que
  Google nous transmet à la connexion. Ton nom Google sert seulement à te proposer un pseudo ;
  il n'est pas enregistré tel quel.
- **Tes parties** : les parties que tu crées ou rejoins, les coups joués (cartes jouées et
  piochées, mains, scores), les résultats de chaque manche et de chaque partie. Ils forment
  ton historique et tes statistiques, et les parties terminées apparaissent aussi dans
  l'historique des autres joueurs de la partie. Les coups servent aussi à améliorer les
  bots du jeu.
- **Sur ton appareil** : le jeton de session qui te garde connecté, et ton profil (pseudo,
  compte Google ou non, mot de passe ou non) pour l'affichage. Ils restent sur ton appareil et sont effacés à la
  déconnexion.
- **Si tu joues sans compte** (« Jouer sans compte ») : le serveur crée un compte invité
  sous un pseudo au hasard (`Guest_` suivi de chiffres) et un mot de passe au hasard, que
  ton appareil garde (dans ce navigateur, pour l'application web) pour te reconnecter. Ce
  compte est enregistré comme n'importe quel autre, et apparaît au classement ; tant que tu
  ne lui choisis pas un mot de passe (**Mon compte**), il est perdu si tu te déconnectes ou
  si les données de l'application (ou du navigateur) sont effacées. Pour limiter la
  création de ces comptes, l'adresse IP qui en demande un est gardée une heure en mémoire
  par le serveur et notée dans son journal.
- **Les journaux du serveur web** : l'adresse IP, la date, la page demandée et le
  navigateur de chaque requête, comme tout serveur web.

### Pourquoi

Uniquement pour faire fonctionner le jeu : te connecter, jouer avec les autres, afficher
ton historique, tes statistiques et le classement, et garder le service en état de marche.

### Ce que ZapZap ne fait pas

- Aucune vente de tes données, et aucun partage au-delà des tiers ci-dessous, chacun pour
  ce qui y est dit.
- Aucune publicité, aucun outil de mesure d'audience ou de suivi, aucun rapport de plantage
  envoyé à un tiers.
- Les seuls tiers impliqués :
  - **Cloudflare**, qui achemine les connexions passant par
    <https://zapzap.vemore.fr.eu.org/> — l'application web et les versions récentes de
    l'application Android — et protège le serveur. Il déchiffre ces connexions (TLS) avant
    de les chiffrer à nouveau vers le serveur, et traite donc au passage le contenu de leurs
    requêtes : ton adresse IP, tes identifiants de connexion (mot de passe ou jeton de
    session) et tes données de jeu. Cloudflare est une entreprise américaine et peut traiter
    ces données hors de l'Union européenne, sous les garanties que le RGPD prévoit pour ces
    transferts (clauses contractuelles types, Data Privacy Framework UE–États-Unis) ; sa
    propre politique de confidentialité s'applique à ce qu'il en garde. Les anciennes
    versions de l'application Android parlent encore au serveur directement, sans passer
    par Cloudflare.
  - **Google**, quand tu choisis de te connecter avec Google (sa propre politique de
    confidentialité s'applique alors).
  - **AWS Bedrock**, quand les bots « LLM » sont activés sur le serveur : la situation de
    jeu d'une partie contre un tel bot (cartes, scores — ni pseudo ni compte) peut être
    envoyée à ce modèle d'IA hébergé pour choisir le coup du bot.

Ce que les autres joueurs voient de toi : ton pseudo, ta présence en ligne, tes parties et
tes résultats (historique, classement).

### Durée de conservation

Ton compte et ses données sont conservés tant que ton compte existe. Quand tu le supprimes,
ton pseudo, ton mot de passe, ton identifiant Google et ton e-mail sont effacés
immédiatement. Tes parties terminées restent dans l'historique des autres joueurs, sous le
nom « Joueur supprimé », sans lien avec toi.

### Supprimer ton compte

- **Dans l'application** (Android ou web) : menu ⋮ en haut à droite → **Mon compte** →
  **Supprimer mon compte**, puis confirme avec ton mot de passe (ou avec Google pour un
  compte Google).
- **Depuis le web, sans installer l'application** :
  <https://zapzap.vemore.fr.eu.org/account/delete> ouvre la page **Mon compte** de
  l'application web — connecte-toi, puis **Supprimer mon compte** et confirme.
- **Par e-mail** : écris à <scribio.ai@gmail.com> depuis l'adresse de ton compte Google, ou
  en donnant ton pseudo, et ton compte sera supprimé de la même façon.
- Une partie en attente doit d'abord être quittée. Dans une partie en cours, tu abandonnes
  ta place : tu en es éliminé et les autres joueurs continuent sans toi.

### Contact

Pour toute question ou demande sur tes données : <scribio.ai@gmail.com>.

---

## English

ZapZap is a multiplayer card game: the Android app and the web app
(<https://zapzap.vemore.fr.eu.org/app/>, where
<https://zapzap.vemore.fr.eu.org/> also leads). Both talk to the same server, run by
ZapZap's developer.

### What ZapZap stores

- **Your account**: your username, a hash of your password (bcrypt — the password itself is
  never stored), when the account was created, when you last signed in, and your total play
  time.
- **If you sign in with Google**: your Google account id and your email address, which
  Google sends at sign-in. Your Google name is only used to suggest a username; it is not
  stored as such.
- **Your games**: the games you create or join, the moves played (cards played and drawn,
  hands, scores), and the results of each round and each game. They make up your history
  and your statistics, and finished games also appear in the history of the other players
  of that game. The moves are also used to improve the game's bots.
- **On your device**: the session token that keeps you signed in, and your profile
  (username, whether it is a Google account, whether it has a password) for display. They stay on your device and are
  erased when you sign out.
- **If you play without an account** ("Play without an account"): the server creates a
  guest account under a random username (`Guest_` and digits) and a random password, which
  your device keeps (this browser, for the web app) to sign you back in. The account is
  stored like any other and appears on the leaderboard; until you choose a password for it
  (**My account**), it is lost if you sign out or the app's (or the browser's) data is
  cleared. To limit how many such accounts are created, the IP address that asks for one is
  kept in the server's memory for an hour and written to its log.
- **Web server logs**: the IP address, time, requested page and browser of each request, as
  any web server keeps.

### Why

Only to run the game: sign you in, let you play with others, show your history, your
statistics and the leaderboard, and keep the service working.

### What ZapZap does not do

- No sale of your data, and no sharing beyond the third parties below, each for what is
  said there.
- No advertising, no analytics or tracking tool, no crash reports sent to a third party.
- The only third parties involved:
  - **Cloudflare**, which routes the connections that go through
    <https://zapzap.vemore.fr.eu.org/> — the web app and recent versions of the Android
    app — and protects the server. It decrypts those connections (TLS) before encrypting
    them again towards the server, and so processes the content of their requests in
    transit: your IP address, your sign-in credentials (password or session token) and your
    game data. Cloudflare is a US company and may process this data outside the European
    Union, under the safeguards the GDPR provides for such transfers (standard contractual
    clauses, the EU–US Data Privacy Framework); its own privacy policy applies to what it
    keeps of it. Older versions of the Android app still talk to the server directly,
    without going through Cloudflare.
  - **Google**, when you choose to sign in with Google (its own privacy policy then
    applies).
  - **AWS Bedrock**, when "LLM" bots are enabled on the server: the game situation of a
    game against such a bot (cards, scores — no username, no account) may be sent to this
    hosted AI model to choose the bot's move.

What other players see of you: your username, whether you are online, your games and your
results (history, leaderboard).

### Retention

Your account and its data are kept as long as your account exists. When you delete it,
your username, password, Google id and email are erased at once. Your finished games stay
in the other players' history under the name "Deleted player", with no link to you.

### Deleting your account

- **In the app** (Android or web): the ⋮ menu at the top right → **My account** → **Delete
  my account**, then confirm with your password (or with Google for a Google account).
- **From the web, without installing the app**:
  <https://zapzap.vemore.fr.eu.org/account/delete> opens the web app's **My account**
  page — sign in, then **Delete my account** and confirm.
- **By e-mail**: write to <scribio.ai@gmail.com> from your Google account's address, or
  giving your username, and your account will be deleted the same way.
- A waiting game must be left first. In a game in progress you give up your seat: you are
  eliminated from it and the other players carry on without you.

### Contact

For any question or request about your data: <scribio.ai@gmail.com>.
