# Premiers pas

RouteDock fait tourner des proxys, des serveurs VPN et des tunnels côte à côte. Sur le canevas, vous reliez des blocs d'**entrée**, par où le trafic arrive, à des blocs de **sortie**, par où il repart. Un chemin d'une entrée à une sortie est une **carte**, et chaque carte s'active séparément.

## Créer une carte

1. Sur **Accueil**, cliquez sur **Nouvelle carte**.

2. Choisissez qui l'utilise : **Applis de ce PC**, **Tout le PC** ou **Téléphone et autres appareils**.

3. Choisissez la sortie : directe, un lien de partage, un abonnement, un serveur proxy connu ou un bloc déjà sur le canevas.

4. Vérifiez le nom et le port, puis cliquez sur **Créer et lancer**. La carte démarre et la connexion est testée.

## Utiliser la carte

- **Navigateurs et applis** : clic droit sur le bloc d'entrée → **Connecter des clients** → **Copier l'adresse/le lien pour les clients**, puis collez-la dans les réglages de proxy de l'appli.
- **Tout le PC** : clic droit sur un bloc HTTP ou SOCKS5 + HTTP → **Connecter des clients** → **Utiliser comme proxy du PC**. Le réglage précédent revient quand la carte s'arrête ou que RouteDock se ferme.
- **Programmes sans réglage de proxy** : une **Redirection de port** pour une seule adresse, ou un **TUN** pour tous les programmes.
- **Téléphones et autres PC** : voir le chapitre « Autres appareils ».

## L'interrupteur général

Le grand interrupteur d'**Accueil** agit sur toutes les cartes. Éteint, les cartes actives refusent les nouvelles connexions et coupent celles en cours. Chaque carte garde son propre état.

## Zone de notification

- Une fois la fenêtre fermée, les cartes continuent dans la zone de notification. Pour quitter à la place, activez **Quitter avec le bouton X** dans Paramètres → **Affichage**.
- Un clic gauche sur l'icône ouvre le panneau d'état : interrupteur général, débit, interrupteurs IF et groupes.
- Le menu du clic droit contient les cartes, **Tout arrêter** et **Quitter**.

# Canevas

## Ajouter et relier des blocs

- Cliquez sur **+** dans la barre d'outils, ou faites un clic droit sur un endroit vide, pour ajouter un bloc.
- Glissez d'une broche de sortie vers la broche d'entrée d'un autre bloc pour les relier.
- Double-cliquez sur un bloc pour le modifier. Lancer, copier, mesurer et regrouper sont dans le menu du clic droit.
- Déplacez la vue avec le bouton central de la souris et zoomez avec la molette. **Ajuster** montre tous les blocs.

## Lignes

- Tirez une ligne par son extrémité pour la déplacer vers une autre broche. Relâchée dans le vide, elle est coupée.
- Double-cliquez sur une ligne pour ajouter un point de courbure. Sélectionnez-le et appuyez sur Suppr pour l'enlever.
- **Forme des lignes**, dans le menu du canevas, propose courbes, angles droits et lignes droites. Le menu d'une ligne ne change que celle-ci.
- Avec **Flux du trafic**, les lignes s'épaississent selon le trafic.

## Ranger

- **Regrouper les blocs** place les blocs sélectionnés dans un cadre nommé, qui se replie en un seul bloc. Maintenez Alt en glissant pour y mettre un bloc ou l'en sortir.
- **Passe-plat** rassemble plusieurs lignes dans une boîte, et une **Paire sans fil** relie deux blocs éloignés sans ligne.
- **Note** pose du texte sur le canevas, et **Mini-carte** affiche l'ensemble et ses zones dans un coin ; sur un grand canevas, seulement les alentours de la vue. Le bouton en bas à droite de celle-ci ouvre une **carte** sur tout le canevas : zoomez avec la molette, faites glisser pour vous déplacer et cliquez sur une zone ou un endroit vide pour y aller.
- Avec **Aligner sur la grille**, les blocs, les points des lignes et les notes s'alignent sur la grille quand vous les glissez.
- En haut à droite s'affiche **la position du centre de la vue** : le chunk, puis l'endroit dans celui-ci. Cliquez dessus pour aller à d'autres coordonnées. Un chunk fait 16 × 16 cases de la grille, avec un + fin au centre, et une bordure hachurée marque la fin du canevas.
- **Zone**, dans le menu du canevas, donne un nom à un endroit. Faites glisser pour peindre ses chunks (avec Maj, un rectangle), puis choisissez un nom et une couleur. La zone au centre de la vue s'affiche à côté des coordonnées ; à partir de deux zones, un bouton de liste à gauche de la barre d'outils (à droite sur un petit écran) y mène. Faites un clic droit dans une zone pour la modifier ou la supprimer.

## Réutiliser des blocs

- Les **Extraits** gardent une copie des blocs sélectionnés. Chaque copie insérée est indépendante, et les mots de passe sont à saisir de nouveau.
- Les **Préfabriqués** restent liés. Après avoir modifié une copie, appliquez les changements à toutes depuis le menu **Préfabriqué**. Ce que vous avez changé à la main dans les autres copies reste.
- Les **Profils** gardent tout le canevas sous un nom, comme Maison et Bureau. Le canevas actuel est enregistré avant chaque changement.
- **Importer une configuration Clash / sing-box** transforme ses serveurs, groupes et règles en blocs. Ce qui n'a pas de bloc correspondant est indiqué dans le journal.
- Profils, extraits et préfabriqués s'enregistrent dans un fichier. Un fichier de profil a toujours un mot de passe. Sans mot de passe, un fichier d'extrait ou de préfabriqué omet les mots de passe et les clés, mais les adresses des serveurs restent lisibles.

## Mode inspection

**Vérifier une liaison** indique si un bloc en atteint un autre, et sinon pourquoi. **Tester les règles** donne, pour un site ou une adresse, la règle qui s'applique.

## Touches

| Touche | Action |
|---|---|
| Ctrl+Z / Ctrl+Y | Annuler / rétablir |
| Ctrl+F | Trouver un bloc |
| Ctrl+A | Tout sélectionner |
| Ctrl+D | Dupliquer |
| Ctrl+G | Regrouper |
| F2 | Renommer |
| Entrée | Modifier |
| Suppr | Supprimer |
| Flèches | Déplacer les blocs sélectionnés |
| Ctrl+flèches | Aller au bloc voisin |
| Ctrl+0 | Ajuster |

# Blocs

## Entrée

| Type | Remarques |
|---|---|
| SOCKS5, HTTP, SOCKS5 + HTTP | Nom d'utilisateur et mot de passe facultatifs. HTTP et SOCKS5 + HTTP peuvent être le proxy du PC |
| SOCKS4 / 4a | Sans mot de passe, à réserver à ce PC |
| HTTPS | Un proxy HTTP sur TLS |
| Serveur Shadowsocks, Hysteria2, VLESS, VMess, Trojan, TUIC, AnyTLS | Les clients se connectent avec un lien de partage ou un code QR |
| Serveur WireGuard, OpenVPN | Ajoutez un appareil, puis donnez-lui son fichier `.conf` ou `.ovpn` |
| Redirection de port | Envoie un port vers une adresse fixe, en TCP, UDP ou les deux |
| Serveur DNS | Répond à ce PC ou à d'autres appareils |
| TUN | Prend le trafic de tous les programmes, de ceux choisis ou de tous les autres. Exige les droits d'administrateur |

- **Adresse d'écoute** : `127.0.0.1` n'accepte que ce PC, `0.0.0.0` accepte aussi les autres appareils.
- **Détecter le nom des sites** lit le nom dans la connexion. Les règles de domaine valent ainsi pour les programmes qui se connectent par adresse IP.
- **Port du fichier PAC** fournit un fichier de proxy automatique à `http://<adresse>:<port>/proxy.pac`.
- Chaque carte peut avoir sa planification, sa limite mensuelle, son DNS et ses domaines autorisés.
- Les requêtes DNS des programmes qu'une carte TUN ne prend pas passent quand même par la carte. Un VPN avec kill switch peut bloquer les nouvelles connexions vers le TUN.

## Sortie

| Type | Remarques |
|---|---|
| Direct | Directement depuis ce PC. La carte réseau et l'ordre IPv4 / IPv6 sont au choix |
| HTTP, HTTPS, SOCKS4, SOCKS5 | Un serveur proxy |
| Shadowsocks | Chiffrements 2022 et AEAD, avec obfs, v2ray-plugin ou ShadowTLS |
| Hysteria2, Hysteria | QUIC. Hysteria2 prend en charge Salamander et le saut de port |
| VLESS, VMess, Trojan | TLS, WebSocket, gRPC, HTTPUpgrade, HTTP et QUIC. VLESS a aussi REALITY et Vision |
| AnyTLS, TUIC | Tunnels TLS et QUIC |
| WireGuard | Lit un fichier `.conf` |
| SSH | Mot de passe ou clé privée. TCP uniquement |
| Abonnement | Charge la liste de serveurs d'un fournisseur et utilise le plus rapide ou celui que vous choisissez |
| Groupe | Plusieurs sorties en une seule |
| Block | Refuse les connexions de la façon choisie |

- **Via** fait passer la connexion de la sortie par une autre sortie.
- **Interface réseau** choisit la carte réseau, un adaptateur VPN ou une ligne directe.
- **Détecter depuis le serveur** remplit le SNI et affiche l'empreinte du certificat. Avec un certificat auto-signé, désactivez la vérification et épinglez l'empreinte.
- **Vérifier la connexion** teste les réglages de l'éditeur avant leur enregistrement.

## Liens de partage et abonnements

- Copiez un lien de partage et choisissez **Depuis un lien de partage (presse-papiers)** dans le menu du canevas pour en faire un bloc. Les liens `ss`, `vless`, `vmess`, `trojan`, `anytls`, `tuic`, `hysteria2`, `hysteria`, `socks` et `http` sont reconnus.
- Un abonnement lit les listes de liens de partage et le YAML de Clash. Si la liste est vide, réglez **Récupérer en tant que** sur Clash ou v2rayN.

# Routage

## Routeur

Les règles sont lues de haut en bas et la première qui correspond s'applique. Le reste part vers **Par défaut**.

1. Clic droit sur le canevas → **Ajouter un routeur** → **Routeur**.

2. Reliez une carte à son entrée, puis double-cliquez sur le routeur.

3. Cliquez sur **Ajouter une règle** et choisissez un modèle ou une règle vide. Ajoutez des conditions avec **Ajouter une condition**.

4. Sous **alors →**, choisissez où part le trafic correspondant.

| Condition | Exemple |
|---|---|
| Domaine | `example.com`, avec ou sans sous-domaines |
| Mot-clé de domaine | `video` |
| IP / plage | `10.0.0.0/8` |
| Pays GeoIP | `kr, jp` |
| Catégorie Geosite | `netflix, category-ads-all` |
| Port de destination | `443, 8000-9000` |
| Programme | `chrome.exe`. Sur ce PC uniquement |
| IP / plage du client | `192.168.0.10` |
| Depuis les cartes | Seulement le trafic des cartes indiquées |
| Liste de règles | Une liste sing-box, Clash, AdGuard ou hosts, par URL ou fichier |

Dans une règle, une seule des conditions de destination (domaine, IP, pays, catégorie, liste) suffit. Port, programme, client et carte doivent correspondre en plus.

## IF

Un bloc IF a deux sorties, **alors** et **sinon**. Il décide selon une condition ou selon un interrupteur que vous basculez. Avec la sortie sur **alors** et Block sur **sinon**, il sert de kill switch. Il se bascule aussi depuis Accueil, la zone de notification, un raccourci, une planification ou une routine.

## Groupe

- **Le plus rapide automatiquement** : mesure les membres et utilise le plus rapide.
- **Basculement dans l'ordre** : passe au membre suivant quand l'actuel ne répond plus.
- **Manuel (en choisir un)** : utilise le membre choisi, y compris depuis la zone de notification ou un raccourci.

## DNS

Un bloc DNS se place juste derrière une carte et traite ses requêtes de noms : plusieurs serveurs (UDP, TCP, DoT, DoH, DoQ, HTTP/3), des règles par domaine et des enregistrements fixes. Chaque serveur peut être interrogé par sa propre sortie.

## Chaînes

Choisissez une autre sortie sous **Via** pour passer par elle. Certaines combinaisons sont impossibles :

- Hysteria et Hysteria2 ne peuvent pas passer par une autre sortie.
- WireGuard et TUIC ont besoin d'UDP et ne peuvent pas passer par un proxy HTTP, HTTPS ou SOCKS4.

# Autres appareils

## Accepter d'autres appareils

1. Réglez l'adresse d'écoute de l'entrée sur `0.0.0.0`.

2. Définissez un nom d'utilisateur et un mot de passe. Sinon, toute personne du réseau peut utiliser la carte.

3. Clic droit sur le bloc → **Connecter des clients** → **Code QR pour les clients** ou **Copier l'adresse/le lien pour les clients**, puis ajoutez-le sur l'appareil.

Si le bloc signale que le pare-feu Windows bloque les autres appareils, choisissez **Autoriser dans le pare-feu Windows** dans son menu. Pour un accès depuis l'extérieur, choisissez **Ouvrir le port sur le routeur** dans le menu (le routeur doit gérer l'UPnP) ou redirigez le port vous-même. Une carte sans authentification et une carte DNS ne peuvent pas être ouvertes. WireGuard, Hysteria2 et TUIC utilisent UDP.

## Abonnement

Activez **Abonnement pour les autres appareils** dans Paramètres → **Accès à distance** et ajoutez son adresse dans l'appli de l'appareil. Les cartes serveur actives arrivent toutes ensemble. Pour les applis Clash, ajoutez `/clash` à l'adresse. WireGuard et OpenVPN n'en font pas partie. L'adresse contient les mots de passe : ne la communiquez à personne.

## Application web

L'application web est la fenêtre de RouteDock dans un navigateur. Elle demande le verrouillage de l'application et un compte web.

1. Activez le verrouillage dans Paramètres → **Verrouillage de l'application**.

2. Dans Paramètres → **Accès à distance**, ajoutez un compte et choisissez ce qu'il peut faire.

3. Activez **Application web**. Sur ce PC, elle s'ouvre à l'adresse affichée.

4. Pour l'ouvrir sur un téléphone ou un autre PC, choisissez un certificat sous **HTTPS** et activez **Autres appareils**.

- Avec un certificat auto-signé, le navigateur avertit à la première visite. Avec un domaine, Let's Encrypt fournit un certificat reconnu et le renouvelle. Si vous ajoutez les enregistrements DNS manuellement, un rappel de renouvellement s'affiche à la place.
- **Appareils enregistrés uniquement** fait attendre un nouvel appareil jusqu'à votre accord.
- **Uniquement les appareils connectés à une carte** n'accepte que les appareils déjà connectés à une carte de ce PC.
- Sous Windows, la ligne **Pare-feu Windows** indique si les autres appareils sont autorisés. Vous pouvez y accorder ou retirer l'autorisation.
- Pour y accéder depuis Internet, choisissez **Ouvrir le port** sur la ligne **Port du routeur** et utilisez l'adresse affichée. Le routeur a besoin de l'UPnP et d'une adresse publique. Le port se ferme quand RouteDock se ferme.
- **Certificat pour les autres appareils** ne montre la page de connexion qu'aux appareils munis d'un fichier créé ici.
- **Mon compte**, dans le navigateur, change le mot de passe et ajoute un code en deux étapes ou une clé d'accès. Les clés d'accès exigent un domaine et un certificat reconnu.
- Ceux qui ont ouvert le canevas voient les pointeurs des autres, leur sélection, et les blocs, lignes et notes pendant qu'on les déplace. Cliquez sur un cercle en haut à gauche pour aller à son pointeur, ou faites un clic droit pour le suivre. La fenêtre du PC peut aussi **Verrouiller la modification**, sur tous les appareils du compte, et **Le déconnecter**.
- **Chat** : quand d'autres personnes sont sur le canevas et qu'aucun bloc n'est sélectionné, appuyez sur Entrée ou sur le bouton de chat en bas à droite. Entrée envoie. Seules les personnes qui ont le canevas ouvert à ce moment reçoivent un message ; il n'est pas enregistré, donc celles qui arrivent plus tard ne le voient pas.
- Les mots de passe et clés enregistrés ne sont jamais envoyés au navigateur.

# Automatisation

## Routines

Une routine exécute ses étapes dans l'ordre quand quelque chose la déclenche. Sur la page **Routines**, cliquez sur **Ajouter une routine**.

| Partie | À définir |
|---|---|
| **Quand** | Le déclencheur : une heure, un réseau, une adresse qui répond, une carte, un interrupteur, une autre routine. Sans lui, elle ne part qu'avec **Lancer maintenant** |
| **Seulement si** | Les conditions vérifiées juste avant le départ |
| **Ce qu’elle fait** | Les étapes : charger un profil, activer ou couper une carte, un interrupteur ou RouteDock, choisir un membre de groupe, notifier, attendre, ou choisir avec **Si** |
| **Quand c’est fini** | Tout laisser, rétablir ce qui a changé, ou faire d'autres étapes |

- **Ce réseau** remplit le réseau actuel, et **Vérifier maintenant** teste une adresse aussitôt.
- **Non** inverse une condition.
- Quand une carte TUN est active, choisissez un adaptateur réseau pour vérifier les adresses. Sinon, le TUN peut répondre lui-même.

## Planification

Les cartes, les interrupteurs IF et les groupes manuels ont une **Planification** dans leur éditeur. Elle suit l'horloge de ce PC tant que RouteDock est ouvert.

## Raccourcis

- Les **Raccourcis** de Paramètres → **Système et démarrage** marchent dans tous les programmes : activer ou couper RouteDock, basculer un interrupteur, passer un groupe au membre suivant.
- Sous Windows, **Créer un raccourci sur le bureau**, dans le menu d'une carte, d'un interrupteur ou d'une routine, place cette action sur le bureau. Si RouteDock est verrouillé, il demande à déverrouiller pour cette action seulement.

## Ligne de commande

`routedock-ctl` pilote RouteDock depuis un terminal ou un script.

| Commande | Action |
|---|---|
| `routedock-ctl status` | Afficher les cartes, interrupteurs et groupes |
| `routedock-ctl start <carte>` | Lancer une carte. Aussi `stop` et `restart`, et `all` pour toutes les cartes |
| `routedock-ctl switch <nom> on` | Allumer un interrupteur IF. Aussi `off` et `toggle` |
| `routedock-ctl group <nom> <membre>` | Choisir un membre de groupe |
| `routedock-ctl profile <nom>` | Charger un profil |
| `routedock-ctl routine <nom> run` | Lancer une routine |

La liste complète est dans Paramètres → **À propos** → **Ligne de commande**.

# Suivi

## Statistiques et connexions

- **Statistiques** montre le trafic total, par carte ou par sortie, en direct ou sur la dernière heure, le dernier jour ou le dernier mois.
- **Connexions** liste les connexions ouvertes avec leur programme, carte, règle et sortie. Elles se ferment une par une ou toutes à la fois.

## Test réseau

- **Test de connexion** ouvre des sites connus à travers une carte et montre la durée de chaque étape. Vous pouvez ajouter vos sites.
- **Test de débit** mesure la réception, l'envoi et la latence d'une carte ou d'une sortie. **Ping en charge** montre de combien le délai augmente quand la ligne est pleine.

## Vérifier une sortie

Dans le menu du clic droit d'un bloc de sortie :

- **Mesurer la latence** et **Tester la vitesse (réception et envoi)** affichent le résultat sur le bloc.
- **Vérifier l’IP et le DNS de la sortie** montre l'adresse vue par les sites et les serveurs DNS utilisés, et avertit s'ils sont dans des pays différents.
- **Surveiller les sorties**, dans Paramètres → **Cartes et DNS**, vous prévient quand une sortie ne répond plus.

## Journal

- Filtrez par carte et par type, ou cherchez avec Ctrl+F.
- Clic droit sur une connexion → **Afficher son chemin sur le canevas** pour voir les blocs traversés.
- Dans Paramètres → **Journaux et sauvegarde**, les journaux peuvent être enregistrés dans des fichiers, adresses masquées si vous le voulez. Les avertissements et erreurs sont toujours gardés 7 jours.

# Paramètres et sauvegarde

Les changements prennent effet avec **Appliquer** ou Ctrl+S. Ctrl+F cherche dans tous les paramètres.

## Démarrage et mises à jour

- **Démarrer à l'ouverture de session** lance RouteDock dans la zone de notification.
- **Exécuter en tant qu'administrateur** (Windows) évite la demande à chaque démarrage d'une carte TUN.
- **Bloquer l'accès externe** (Windows) ajoute une règle de pare-feu qui tient les autres appareils à l'écart de toutes les cartes.
- **Rechercher les mises à jour automatiquement** vérifie une fois par jour. Les versions installées se mettent à jour depuis l'application.

## Sauvegarde

- **Sauvegarder les paramètres** réunit blocs, paramètres, profils, extraits et préfabriqués dans un fichier `.rdconf` chiffré. Sans son mot de passe, il ne s'ouvre pas.
- À la restauration, **Remplacer** écrase tout et **Ajouter** place les blocs à côté des vôtres. Les profils, extraits et préfabriqués remplacés ne reviennent pas avec Annuler.
- Les fichiers de **Sauvegarder les paramètres automatiquement** ne s'ouvrent qu'avec ce compte utilisateur. **Restaurable sur d'autres PC** lève cette limite, mais le fichier contient alors les mots de passe en clair.
- N'ouvrez que les fichiers de personnes de confiance. Votre trafic va là où le fichier l'indique.

## Dossier des paramètres

| Système | Dossier |
|---|---|
| Windows | `%APPDATA%\RouteDock` |
| macOS | `~/Library/Application Support/RouteDock` |
| Linux | `~/.config/RouteDock` |

Pour un autre dossier, définissez la variable d'environnement `ROUTEDOCK_HOME`. Les mots de passe et les clés sont enregistrés chiffrés.

# Verrouillage de l'application

Le verrouillage chiffre tous les paramètres et demande à déverrouiller à l'ouverture de la fenêtre et avant toute modification. Les cartes continuent de tourner.

## L'activer

1. Ajoutez un moyen de déverrouillage dans Paramètres → **Verrouillage de l'application**.

2. Notez la **Phrase de récupération**. Elle ouvre les paramètres quand tous les autres moyens sont perdus. Sans elle, ils sont irrécupérables.

3. Choisissez quand verrouiller : après un temps sans saisie, ou en même temps que l'ordinateur.

## Moyens de déverrouillage

| Moyen | Fonctionne sur |
|---|---|
| Mot de passe | Tout PC |
| PIN | Ce PC et ce compte utilisateur |
| Fichier de clé | Tout PC. À garder sur une clé USB |
| Windows Hello, Touch ID, empreinte digitale | Ce PC et ce compte utilisateur |
| Clé de sécurité (FIDO2), YubiKey | Tout PC Windows |
| Clé d'accès du téléphone | Ce PC et ce compte utilisateur |
| Réseau de confiance, serveur de clés de l'entreprise, ce compte système | Lance les cartes sans rien demander. La fenêtre demande toujours |

Un seul moyen suffit à ouvrir : ajoutez-en au moins deux.

## Plus de protection

- **Code en deux étapes** demande aussi le code d'une appli d'authentification.
- **Verrou administrateur** réserve la modification des paramètres aux moyens de l'administrateur. Les autres ne font qu'ouvrir RouteDock.
- **Mettre le verrouillage en pause** suspend le verrouillage automatique pour un temps.
- **Effacer après des échecs** supprime les paramètres après le nombre d'essais ratés que vous fixez.

# Ligne directe

Une ligne directe envoie les blocs choisis directement par une carte réseau, même quand un VPN ou un TUN prend tout le réseau du PC.

Ce trafic montre votre véritable adresse IP et n'est pas protégé par le VPN. Sur un réseau d'entreprise ou d'école, cela peut enfreindre le règlement, et vous êtes responsable de cet usage.

## La configurer

1. Dans Paramètres → **Ligne directe**, ajoutez une VM et choisissez sa carte réseau.

2. Lisez l'avertissement, cochez la case et créez-la. La première fois, l'image de la VM est téléchargée.

3. Dans l'éditeur d'un bloc de sortie, choisissez la ligne directe sous **Interface réseau**.

## Ce qu'il faut

| Système | Nécessaire |
|---|---|
| Windows, **Rapide (Hyper-V)** | Pro, Enterprise ou Education, et les droits d'administrateur |
| Windows, **Compatible (QEMU)** | Toute édition. Un téléchargement en plus dans les paramètres, et [Npcap](https://npcap.com) à installer vous-même |
| Linux | `ip` (iproute2) et `pkexec`. Utilise un espace de noms réseau au lieu d'une VM |
| macOS | Apple Silicon |

Avec Hyper-V, la VM apparaît sur le routeur comme un appareil distinct. Si votre fournisseur ne donne qu'une adresse par ligne, elle peut ne pas en obtenir.

## En cas d'échec de connexion

- **Vérifier maintenant** teste la VM aussitôt et montre son état.
- **Récupérer automatiquement** redemande une adresse, puis redémarre la VM.
- Si Hyper-V échoue sans cesse, choisissez **Compatible (QEMU)** sous **Mode d'exécution des VM**.

# Dépannage

| Problème | Que faire |
|---|---|
| Une carte ne démarre pas | Lisez la raison sur la carte. Si le port est occupé, changez-le ou fermez l'autre programme |
| Connecté, mais aucun site ne s'ouvre | Vérifiez l'interrupteur général d'Accueil, puis les règles du routeur et les domaines autorisés. **Tester les règles** montre la règle appliquée |
| Les autres appareils ne se connectent pas | Réglez l'adresse d'écoute sur `0.0.0.0`, autorisez-la dans le pare-feu et, depuis l'extérieur, redirigez le port |
| Erreur de certificat ou de nom de serveur | Cliquez sur **Détecter depuis le serveur** dans l'éditeur de la sortie |
| Un abonnement est vide | Réglez **Récupérer en tant que** sur Clash ou v2rayN |
| TUN ne démarre pas | Acceptez la demande d'administrateur. Si cela échoue encore, changez de pile |
| IPv6 ne marche plus avec TUN | Désactivez **Route stricte** |
| Une sortie est lente ou instable | Comparez-la aux autres avec **Mesurer la latence** et **Test de débit** |
| Mot de passe du verrouillage oublié | Utilisez un autre moyen de déverrouillage ou la phrase de récupération |

## Obtenir de l'aide

- Bugs et idées : [ouvrir une issue](https://github.com/NenkaLab/route-dock/issues)
- Problèmes de sécurité : [signaler en privé](https://github.com/NenkaLab/route-dock/security/advisories/new)
- Problèmes d'accessibilité : [nous le dire](https://github.com/NenkaLab/route-dock/issues/new?template=accessibility.yml)
