# Credits

What the app ships that this project did not make, and what it made itself.

- **Head model.** "Infinite, 3D Head Scan" by Lee Perry-Smith, licensed under CC BY 3.0
  ([Creative Commons Attribution 3.0 Unported](https://creativecommons.org/licenses/by/3.0/)).
  The scan's licence file, as the three.js repository carries it
  ([LeePerrySmith_License.txt](https://github.com/mrdoob/three.js/blob/r128/examples/models/gltf/LeePerrySmith/LeePerrySmith_License.txt)),
  reads: "Infinite, 3D Head Scan by Lee Perry-Smith is licensed under a Creative Commons
  Attribution 3.0 Unported License. Based on a work at www.triplegangers.com." Changes made:
  the scan was registered to the fsaverage head, its inner surfaces were removed, and it was
  reduced to 9203 vertices. It stands for a head in general; it is not the head of anyone
  who used the app. Both addresses were opened on 2026-12-19.
- **Brain surface.** fsaverage, the average subject of FreeSurfer: its pial surface at
  fsaverage5 resolution (20484 vertices). What was read about its licence is in
  [Analysis](../analysis.md) ("Where the weights come from").
- **3D drawing.** three.js r128, by Mr.doob and the three.js authors, MIT licence
  (`app/ui/vendor/three/LICENSE`).
- **Fonts.** Inter and Bricolage Grotesque, SIL Open Font License 1.1 (the licence files
  are beside the fonts in `app/ui/fonts/`).
- **Headset in the fit view.** Drawn in code (`app/ui/js/scene3d/headset.js`): this
  project's own drawing, with no wordmark and no logo.
- **Areas.** Where each of the five areas is drawn, and which part of the brain surface is
  shaded for it, was computed with MNE-Python on the fsaverage files.

The same credits are in the app under "About" and in `app/ui/assets/CREDITS.md`.
