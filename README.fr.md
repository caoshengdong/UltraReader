<img src="share/ultrareader.svg" width="96" alt="">

# UltraReader

[English](README.md) | [简体中文](README.zh-CN.md) | [日本語](README.ja.md) | [Español](README.es.md) | [Français](README.fr.md) | [Deutsch](README.de.md)

Un lecteur natif de PDF et de livres numériques pour Linux. Il ouvre les **PDF, EPUB, MOBI / AZW3, FB2, Word (DOCX), ODT, HTML, Markdown, TXT et bandes dessinées CBZ / CBT**. Aucun compte n’est nécessaire. L’interface utilise **Native Shell (NSH) et TSX**, sans Qt, Electron ni WebView.

![L’accueil : livres en cours avec leur progression, objectif de lecture et derniers ajouts](docs/img/fr/home.webp)

<table>
  <tr>
    <td width="50%"><img src="docs/img/fr/read-sepia.webp" alt="Deux pages d’un livre sur papier sépia"><br>Le papier du livre va jusqu’aux bords de la fenêtre</td>
    <td width="50%"><img src="docs/img/fr/read-dark.webp" alt="Deux pages d’un livre la nuit"><br>Les mêmes pages la nuit</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/img/fr/player.webp" alt="Le lecteur à voix haute, avec la couverture et le texte par phrases"><br>Lecture à voix haute, phrase par phrase</td>
    <td width="50%"><img src="docs/img/fr/columns.webp" alt="Un PDF sur deux colonnes avec son sommaire dans le panneau latéral"><br>Un PDF sur deux colonnes et son sommaire</td>
  </tr>
</table>

## Fonctions

- **Des livres composés en pages** : police, taille, graisse, espacement et marges, pour tous les livres ou un seul. Recherche, sélection et surlignage comme dans un PDF.
- **Accueil et bibliothèque** : lectures en cours, objectif quotidien, couvertures, recherche, favoris, listes et catalogues OPDS.
- **Lecture à voix haute** : texte par phrases, chapitres, vitesse et minuterie. Avec la voix du système, une voix libre sur votre ordinateur, ou votre propre clé MiniMax, ElevenLabs, Azure, CosyVoice et autres.
- **Pour les articles** : lecture par colonne, aperçu des citations et des figures, deux endroits à la fois, retour au code LaTeX avec SyncTeX.
- **Notes** : surlignage, soulignement, écriture à la main et notes collées, exportables en Markdown, HTML, CSV ou texte. Le fichier d’origine ne change pas.
- **Tourner la page sans rien toucher** : pincez deux fois devant la caméra. La reconnaissance se fait sur votre ordinateur.
- **Graphe de connaissances du livre** (`k`) : un modèle de langage que vous connectez, y compris en local avec Ollama, lit chapitre par chapitre et relève personnes, lieux, événements, choses et leurs relations. Chaque entrée s’appuie sur une citation vérifiée et mène au passage.
- **Et aussi** : onglets, palette de commandes (Ctrl+K), dictionnaires hors ligne, formulaires, impression, statistiques, sauvegarde et synchronisation, quatorze thèmes et dix-neuf langues.

## Configuration requise

L’application vise pour l’instant **Linux**. Le dépôt contient PDFium et ONNX Runtime pour x86-64.

- [Native Shell (NSH)](https://github.com/longbridge/nsh)
- Rust et Cargo, un compilateur C++20 et CMake 3.25 ou plus récent
- GTK4 et SDL3
- Une caméra, seulement pour les gestes

## Compiler et installer

Il n’y a pas encore de paquet prêt à installer. À la racine du dépôt :

```bash
export LD_LIBRARY_PATH="$PWD/third_party/pdfium/lib:$PWD/third_party/onnxruntime/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
nsh package nsh-app --target linux --icon share/ultrareader.svg
bin/install
```

L’installation se fait dans `~/.local`. Lancez ensuite `ultrareader path/to/book.epub`, ou ouvrez **UltraReader** depuis le menu des applications.

## Vie privée

Les livres, les PDF et les images de la caméra sont traités sur votre ordinateur et ne sont pas envoyés en ligne. Si vous choisissez une voix ou un modèle en ligne, les phrases lues à voix haute ou les chapitres analysés sont envoyés à ce service, et seulement dans ce cas. Les livres avec DRM ne s’ouvrent pas.

## Licence

[Licence MIT](LICENSE). Les composants et modèles tiers gardent leurs propres licences ; voir [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

Les tests, tous les raccourcis, les gestes et l’organisation du projet sont décrits dans le [README en anglais](README.md). Ce texte est une traduction automatique ; les corrections sont les bienvenues.
