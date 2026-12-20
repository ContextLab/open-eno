# Credits for the files in this folder

- **Head.** "Infinite, 3D Head Scan" by Lee Perry-Smith, licensed under CC BY 3.0
  (Creative Commons Attribution 3.0 Unported, https://creativecommons.org/licenses/by/3.0/).
  The scan's own licence file, as the three.js repository carries it
  (https://github.com/mrdoob/three.js/blob/r128/examples/models/gltf/LeePerrySmith/LeePerrySmith_License.txt),
  reads: "Infinite, 3D Head Scan by Lee Perry-Smith is licensed under a Creative Commons
  Attribution 3.0 Unported License. Based on a work at www.triplegangers.com."
  Changes made: the scan was registered to the fsaverage head, its inner surfaces were removed
  and it was reduced to 9203 vertices (by the `scripts/export_meshes.py` of the brain-mapper
  project, from whose `meshes.json` the head in `meshes.json` here comes). It stands for a
  head in general; it is not the head of anyone who used this app.
- **Brain surface.** fsaverage, the average subject of FreeSurfer: its pial surface at
  fsaverage5 resolution (20484 vertices). Changes made: 72 of its vertices were moved, by at
  most 1.5 mm, so that the two halves no longer reach into each other and no triangles cut
  each other (`scripts/meshes/repair_meshes.py`). What was read about its licence, and what was not
  found, is in `docs/analysis.md` ("Where the weights come from").
- **3D drawing.** three.js r128, by Mr.doob and the three.js authors, MIT licence
  (`../vendor/three/LICENSE`).
- **Headset in the fit view.** Drawn in code in `../js/scene3d/headset.js`; this project's
  own drawing, with no wordmark and no logo. `fit.json` holds where it sits on this head: the
  skin under each ear-cushion ring, the scalp's profile under the band, and the four contact
  sites.
- **Areas.** `areas-display.json` holds where each of the five areas is drawn and which part
  of the brain surface is shaded for it, computed with MNE-Python on the fsaverage files for
  this project's head model.
