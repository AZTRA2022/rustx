# Remote Share (« Fichiers »)

Explorateur de fichiers entre les PC du réseau local : parcourir une autre
machine, télécharger depuis elle, lui envoyer des fichiers.

- Page : `app/page.rsx` ; logique : `src/main.rs`.
- Serveur HTTP de chaque copie : `src/net.rs` (port 7878, ou le suivant libre ;
  `RXFILES_PORT` le change).
- Découverte des machines : `src/discovery.rs`.
- Invitations : `src/invite.rs` (règles) et `src/net.rs` (routes HTTP).

## Découverte des machines

### Wi-Fi 2,4 GHz, 5 GHz ou Ethernet : un seul réseau

La bande Wi-Fi et le câble ne sont que la couche physique. La box ou le point
d'accès relie ces liens dans un même réseau IP : un portable en 5 GHz, une tour
en Ethernet et une tablette en 2,4 GHz ont des adresses du même sous-réseau
(par exemple 192.168.1.0/24) et reçoivent les mêmes diffusions. Le code ne
connaît donc pas la bande : il parle à chaque **interface IPv4 active**.

Seules exceptions, qu'aucun logiciel ne contourne : un « réseau invité » ou
l'*isolation des clients* (AP isolation) activée sur le point d'accès.

### Le protocole

Datagrammes UDP texte, sur le port **7879** :

| Message                         | Sens                                                     |
|---------------------------------|----------------------------------------------------------|
| `RXF2 HERE <port> <id> <nom>`   | « je suis là » : toutes les 2 s                          |
| `RXF2 WHO <port> <id> <nom>`    | « qui est là ? » : au démarrage et quand une adresse change |
| `RXF1 <port> <nom>`             | ancien format, encore lu et dit pour les copies d'avant   |

`<port>` est le port HTTP de la copie, `<id>` un identifiant tiré au démarrage
(une copie ne s'écoute pas elle-même, et une machine entendue par deux
interfaces reste une seule machine).

Chaque annonce part :

1. à l'**adresse de diffusion dirigée** de chaque sous-réseau (adresse IP avec
   tous les bits d'hôte à 1, RFC 919 / RFC 922) : `192.168.1.255` pour
   `192.168.1.20/24` ;
2. à la diffusion limitée `255.255.255.255` ;
3. au groupe **multicast** `239.255.78.79` (portée locale, RFC 2365), sur chaque
   interface, TTL 1 : certains points d'accès filtrent les diffusions mais
   laissent passer le multicast, ou l'inverse.

Une copie qui reçoit un `WHO` répond `HERE` **directement** à l'expéditeur :
une machine qui démarre voit les autres en quelques millisecondes (5 ms
mesurés sur 127.0.0.1 et par les interfaces de la machine de test), sans
attendre leur prochaine annonce.

- Hors ligne : rien entendu depuis 7 s (trois annonces perdues).
- Oubliée : rien entendu depuis 5 min.
- Changement de réseau : les interfaces sont relues toutes les 0,5 s ; une
  nouvelle adresse (Wi-Fi rebranché, nouveau bail DHCP) déclenche un `WHO`.

### Deux prises UDP

- **Écoute** sur 7879 avec `SO_REUSEADDR` et `SO_REUSEPORT` (via `socket2`) :
  plusieurs copies sur la même machine entendent toutes les diffusions. Si une
  ancienne copie tient le port sans le partager, l'écoute réessaie toutes les
  5 s.
- **Parole** sur un port éphémère : elle envoie les annonces et reçoit les
  réponses directes. Sous Linux, un datagramme direct vers un port partagé
  n'arrive qu'à une seule des prises ; un port éphémère n'est qu'à soi.

L'écran **Machines** liste en direct (relu chaque seconde) les machines
entendues, avec « en ligne » ou « vue il y a N s ».

## Appariement par invitation

Depuis une machine découverte, **Inviter**. L'autre machine reçoit une
notification système avec **Accepter** / **Refuser**, et un dialogue dans la
fenêtre de l'application ; la première réponse compte. Sans réponse en 60 s,
l'invitation tombe.

```mermaid
sequenceDiagram
    autonumber
    participant A as Machine A (invite)
    participant B as Machine B (invitée)
    participant U as Utilisateur de B
    A->>B: GET /api/invite?name&email&port (sans code)
    Note over B: limite : 1 en attente par adresse,<br/>3 par 10 min, 3 en attente au total
    B->>U: notification « A vous invite » + dialogue
    alt Accepter (moins de 60 s)
        U-->>B: Accepter
        B-->>A: 200 { name, email, code de B }
        A->>B: POST /api/paired?code=<code de A> (X-Code: code de B)
        Note over B: accepté seulement si une invitation<br/>de cette adresse vient d'être acceptée (une fois)
        B-->>A: 200
        Note over A,B: chacune ajoute l'autre à ses appareils
    else Refuser
        U-->>B: Refuser
        B-->>A: 403 Invitation refusée
    else Pas de réponse
        B-->>A: 408 Pas de réponse à l'invitation
    end
```

### Sécurité

- Une invitation ne donne **aucun accès** : le code de B ne part qu'en réponse
  à un « Accepter » explicite, et celui de A seulement ensuite, dans une
  requête qui porte déjà le code de B.
- Une acceptation ne sert qu'une fois, et seulement pour l'adresse qui a
  invité, dans les deux minutes.
- Anti-spam : une invitation en attente par adresse, trois par adresse et par
  dix minutes, trois en attente au total (`429` au-delà).
- Les noms reçus sont coupés à 64 signes, sans caractères de contrôle.
- L'appariement manuel (adresse + code à six chiffres) reste disponible
  (bouton **Code**, ou **Associer**). Cinq codes faux d'une même adresse la
  font attendre une minute.
- Limite connue : HTTP en clair sur le réseau local, comme le reste de
  l'application. Quelqu'un qui écoute le réseau au moment de l'échange voit
  les codes.

### Tests

`cargo test -p remote-files` : analyse des annonces, diffusion dirigée,
départ et oubli des machines, découverte en moins d'une seconde (sur
127.0.0.1 et par les interfaces), limite d'invitations, et échange des codes
entre deux serveurs sur 127.0.0.1 (acceptée, refusée, expirée). La question
« accepter ? » est une fonction injectable (`net::Hooks`) : les tests ne
montrent aucune notification.

## Références

- [RFC 919](https://www.rfc-editor.org/rfc/rfc919) : diffusion de datagrammes Internet (broadcast).
- [RFC 922](https://www.rfc-editor.org/rfc/rfc922) : diffusion en présence de sous-réseaux (adresse de diffusion dirigée).
- [RFC 1112](https://www.rfc-editor.org/rfc/rfc1112) : multicast IP (IGMP).
- [RFC 2365](https://www.rfc-editor.org/rfc/rfc2365) : multicast de portée administrative (239.0.0.0/8).
- [RFC 6762](https://www.rfc-editor.org/rfc/rfc6762) : Multicast DNS, l'idée du « qui est là ? » à réponse immédiate.
- [RFC 6763](https://www.rfc-editor.org/rfc/rfc6763) : DNS-SD, découverte de services.
- [socket(7)](https://man7.org/linux/man-pages/man7/socket.7.html) : `SO_REUSEADDR`, `SO_REUSEPORT`.
- [getifaddrs(3)](https://man7.org/linux/man-pages/man3/getifaddrs.3.html) : liste des interfaces et de leurs masques.
