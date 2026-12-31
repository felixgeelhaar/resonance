// Original acoustic-inspired ensemble, created from code only.
// A quiet eight-bar motif; no recordings or existing song material.
tempo 94

track keys {
  acoustic: felt_piano
  section main [8 bars] {
    note: [D4 . F4 . A4 . E4 . G4 . B4 . E4 . G4 . D4 . F4 . A4 . C5 . G4 . E4 . F4 . D4 .] vel [70 . 54 . 61 . 49 . 60 . 53 . 66 . 48 . 69 . 51 . 58 . 45 . 60 . 53 . 50 . 42 .]
  }
}

track guitar {
  acoustic: plucked_guitar
  section main [8 bars] {
    note: [. A3 . . D4 . . F4 . B3 . . G4 . . E4 . A3 . . D4 . . C4 . G3 . . E4 . . D4] vel [. 52 . . 49 . . 43 . 57 . . 40 . . 51 . 52 . . 46 . . 42 . 51 . . 44 . . 36]
  }
}

track double_bass {
  acoustic: upright_bass
  section main [8 bars] {
    note: [D2 . D2 . G2 . E2 . D2 . A2 . G2 . D2 .] vel [74 . 57 . 71 . 58 . 72 . 56 . 69 . 51 .]
  }
}

track strings {
  acoustic: bowed_strings
  section main [8 bars] {
    note: [. . A3 . B3 . G3 . A3 . E3 . G3 . D3 .] vel [. . 30 . 25 . 32 . 29 . 25 . 27 . 23 .]
  }
}

track brushes {
  acoustic: brush_kit
  section main [8 bars] {
    kick: [X . X . X . X . X . X . X . X .] vel [42 . 33 . 43 . 34 . 40 . 31 . 37 . 32 .]
    snare: [. X . X . X . X . X . X . X . X] vel [. 35 . 43 . 34 . 40 . 35 . 42 . 33 . 38]
    hat: [. X . X . X . X . X . X . X . X . X . X . X . X . X . X . X . X] vel [. 26 . 18 . 23 . 16 . 25 . 19 . 24 . 18 . 26 . 18 . 23 . 16 . 25 . 19 . 24 . 18]
  }
}
