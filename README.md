# App Mac « KR Advisory — Mise en ligne »

Petite app qui pilote la mise en ligne du thème [kokodnb/kr-advisory-theme](https://github.com/kokodnb/kr-advisory-theme) :

- statut de la dernière mise en ligne et bouton **Mettre en ligne maintenant** ;
- historique des versions du thème et **retour à une version précédente** (sans effacer l'historique) ;
- notification macOS quand une mise en ligne est terminée ou a échoué ;
- raccourcis vers le site, l'admin WordPress et GitHub ;
- **aperçu local** : charge la branche `essai` dans le WordPress local (app Local,
  site `kr-advisory`), puis **Publier sur le site** fusionne `essai` dans `main`.

## Installer

1. Onglet **Releases** du dépôt → télécharger `KR-Advisory.dmg`.
2. Ouvrir le .dmg, glisser **KR Advisory** dans **Applications**.
3. Premier lancement : l'app n'est pas signée par Apple. Si macOS la bloque,
   Réglages Système → Confidentialité et sécurité → **Ouvrir quand même**.

## Jeton GitHub

Au premier lancement, l'app demande un jeton « fine-grained » :
accès au seul dépôt `kr-advisory-theme`, permissions **Actions** et **Contents** en *Read and write*.
Le jeton est rangé dans le Trousseau macOS.

## Développement

Le .dmg est compilé automatiquement par GitHub Actions (`.github/workflows/build.yml`)
à chaque modification de la branche `main`.
