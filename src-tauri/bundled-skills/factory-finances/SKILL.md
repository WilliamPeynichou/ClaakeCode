---
name: factory-finances
description: Suit localement les dépenses et revenus de Claake Code (Cloudflare, Vercel, Apple, fournisseurs d'IA, autre) dans une seule devise, avec un résumé mensuel et un export CSV. À utiliser avec /factory-finances ou quand l'utilisateur veut noter un coût ou un revenu.
---

# /factory-finances : dépenses et revenus

Un registre local, rien de plus. Le script `scripts/finances.py` (dossier de ce skill) écrit dans une base SQLite sur cette machine.

## À dire à l'utilisateur au premier usage
- Pas de connexion bancaire, pas de lecture automatique des factures ni de l'usage chez Cloudflare, Vercel, Apple ou les fournisseurs : seules les lignes saisies comptent.
- Ce n'est pas un logiciel de comptabilité. Aucune garantie fiscale ou comptable ; pour la TVA ou les impôts, il faut un professionnel.
- Le résumé additionne les montants enregistrés du mois. Il ne prévoit rien.

## Règles
1. Aucune donnée secrète : jamais de numéro de carte, IBAN, clé d'API, jeton ou mot de passe dans une description. Si l'utilisateur en donne, ne les recopie pas.
2. Aucun réseau. N'invente aucun montant : demande-le.
3. Base par défaut : dossier de configuration de l'utilisateur (`claakecode/factory-finances/ledger.sqlite3`). Un autre chemin passe par `--db`, placé avant la commande. Le script refuse une base ou un export dans un dépôt git : les montants ne doivent jamais être commités.
4. `update` et `delete` modifient pour de bon. Avant, montre la ligne (`list`), demande un « oui » explicite avec l'outil `question`, puis seulement ajoute `--yes`. Sans ce « oui » dans la conversation, n'ajoute jamais `--yes`.

## Démarrage
Pose les questions avec l'outil `question` :
1. La devise : un seul code de trois lettres en majuscules (ex. `EUR`), avec deux décimales. Toutes les lignes sont dans cette devise ; pas de conversion.
2. La période : le mois voulu (`AAAA-MM`).
Si la base n'existe pas : `python3 <dossier du skill>/scripts/finances.py init --currency EUR`. `init` n'écrase jamais une base existante. Si `python3` manque, dis-le et n'invente pas le résultat.

## Commandes
Toutes affichent du JSON. Code 0 : succès ; 2 : erreur expliquée sur stderr.
- Ajouter : `finances.py add --date 2026-12-01 --kind expense --category cloudflare --amount 5.00 --description "Workers Paid" --recurrence monthly`
  - `--kind` : `expense` ou `revenue`.
  - `--category` : `cloudflare`, `vercel`, `apple`, `providers` (fournisseurs d'IA), `other`.
  - `--amount` : positif, point décimal, au plus deux décimales (`12`, `12.5`, `12.50`). Stocké en centimes entiers, sans flottant.
  - `--date` : date réelle `AAAA-MM-JJ`.
  - `--recurrence` (facultatif) : `none`, `monthly`, `yearly`. C'est une étiquette de rappel : elle ne crée aucune ligne. Le mois suivant, propose d'ajouter les lignes récurrentes, avec accord.
- Lister : `finances.py list --month 2026-12` (sans `--month` : tout).
- Corriger : `finances.py update 3 --amount 6.00 --yes` (seulement les champs à changer ; voir règle 4).
- Supprimer : `finances.py delete 3 --yes` (voir règle 4).
- Résumé : `finances.py summary --month 2026-12` : revenus, dépenses, solde (revenus moins dépenses), totaux par catégorie, nombre de lignes.
- Export : `finances.py export --output <fichier.csv> [--month 2026-12]`. Fichier privé, jamais écrasé. Choisis un chemin hors dépôt git.

## Réponse
Montre le résumé en tableau court : revenus, dépenses, solde, puis les catégories. Rappelle la devise. Si le mois n'a aucune ligne, dis-le au lieu d'afficher un solde comme une information.

## Vérifier le script
Dans le dossier du skill : `python3 -m unittest discover -s tests`.
