export function LogoCloudMark() {
  return (
    <svg
      className="brand-logo-svg"
      viewBox="0 0 46 42"
      width="42"
      height="38"
      aria-hidden="true"
    >
      <defs>
        <linearGradient id="logoBlueGrad" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor="#4ee0ff" />
          <stop offset="48%" stopColor="#00aff0" />
          <stop offset="52%" stopColor="#0095dc" />
          <stop offset="100%" stopColor="#006fc2" />
        </linearGradient>
        <linearGradient id="logoGloss" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor="#ffffff" stopOpacity="0.82" />
          <stop offset="100%" stopColor="#ffffff" stopOpacity="0.05" />
        </linearGradient>
        <filter id="logoShadow" x="-15%" y="-15%" width="130%" height="140%">
          <feDropShadow dx="0" dy="2" stdDeviation="1.6" floodColor="#004d8c" floodOpacity="0.32" />
        </filter>
      </defs>
      <g filter="url(#logoShadow)">
        <path
          d="M15.5 7.5a10 10 0 0 1 16.4 3.4 9.2 9.2 0 0 1 8.8 11.4A9.8 9.8 0 0 1 31.2 35a10.4 10.4 0 0 1-16.8-2.9A9.3 9.3 0 0 1 5.4 20.5 9.8 9.8 0 0 1 15.5 7.5Z"
          fill="#ffffff"
          stroke="#ffffff"
          strokeWidth="3.2"
          strokeLinejoin="round"
        />
        <path
          d="M15.5 7.5a10 10 0 0 1 16.4 3.4 9.2 9.2 0 0 1 8.8 11.4A9.8 9.8 0 0 1 31.2 35a10.4 10.4 0 0 1-16.8-2.9A9.3 9.3 0 0 1 5.4 20.5 9.8 9.8 0 0 1 15.5 7.5Z"
          fill="url(#logoBlueGrad)"
        />
        <path
          d="M16.2 9.5a8.5 8.5 0 0 1 14.2 2.6 7.8 7.8 0 0 1 7.4 6.6c-4.5 2.4-10.3 3.4-15.6 3.2-5.4-.2-10.4-1.3-14.2-3.3a8.2 8.2 0 0 1 8.2-9.1Z"
          fill="url(#logoGloss)"
        />
        {/* Eighth note + play arrow emblem */}
        <path
          d="M20.5 26.2a3.1 2.4 0 1 1-1.6-2.1v-9.6l10.2-2.2v10.9a3.1 2.4 0 1 1-1.6-2.1v-5.7l-7 1.5v9.3Z"
          fill="#ffffff"
        />
      </g>
    </svg>
  )
}

export function HeroBannerArtwork() {
  return (
    <svg
      className="hero-artwork-svg"
      viewBox="0 0 1280 124"
      preserveAspectRatio="xMidYMid slice"
      aria-hidden="true"
    >
      <defs>
        <radialGradient id="heroSkyGlow" cx="28%" cy="35%" r="65%">
          <stop offset="0%" stopColor="#6be6ff" stopOpacity="0.65" />
          <stop offset="55%" stopColor="#00aff0" stopOpacity="0.1" />
          <stop offset="100%" stopColor="#005cb8" stopOpacity="0.35" />
        </radialGradient>
        <linearGradient id="arrowCyan" x1="0" y1="0" x2="1" y2="1">
          <stop offset="0%" stopColor="#8df2ff" />
          <stop offset="100%" stopColor="#0083d6" />
        </linearGradient>
        <linearGradient id="arrowNavy" x1="0" y1="0" x2="1" y2="0">
          <stop offset="0%" stopColor="#0a2896" />
          <stop offset="100%" stopColor="#1b5be0" />
        </linearGradient>
        <linearGradient id="starGlow" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor="#ffffff" />
          <stop offset="100%" stopColor="#8cecff" />
        </linearGradient>
        <linearGradient id="speakerRim" x1="0" y1="0" x2="1" y2="1">
          <stop offset="0%" stopColor="#ffffff" />
          <stop offset="45%" stopColor="#c7d8e8" />
          <stop offset="100%" stopColor="#6e869e" />
        </linearGradient>
        <radialGradient id="speakerCone" cx="42%" cy="38%" r="60%">
          <stop offset="0%" stopColor="#4f5f70" />
          <stop offset="55%" stopColor="#1c2430" />
          <stop offset="100%" stopColor="#0c1017" />
        </radialGradient>
        <linearGradient id="rainbowArc" x1="0" y1="0" x2="1" y2="0">
          <stop offset="0%" stopColor="#ff6b35" />
          <stop offset="38%" stopColor="#ffd426" />
          <stop offset="72%" stopColor="#8be01e" />
          <stop offset="100%" stopColor="#32d5ff" />
        </linearGradient>
        <pattern id="diagStripes" width="7" height="7" patternUnits="userSpaceOnUse" patternTransform="rotate(35)">
          <line x1="0" y1="0" x2="0" y2="7" stroke="#b8f4ff" strokeWidth="2.8" strokeOpacity="0.55" />
        </pattern>
        <pattern id="halftoneDots" width="10" height="10" patternUnits="userSpaceOnUse">
          <circle cx="3" cy="3" r="1.7" fill="#062c6e" fillOpacity="0.22" />
        </pattern>
      </defs>

      <rect width="1280" height="124" fill="url(#heroSkyGlow)" />

      {/* Left-side Frutiger Metro halftone & stripes */}
      <circle cx="90" cy="24" r="52" fill="url(#halftoneDots)" />
      <circle cx="242" cy="18" r="36" fill="url(#diagStripes)" />
      <circle cx="715" cy="96" r="46" fill="url(#diagStripes)" opacity="0.65" />

      {/* Dynamic 2000s vector arrows */}
      <g opacity="0.45">
        <path
          d="M520 62 L665 62 L665 44 L718 74 L665 104 L665 86 L520 86 Z"
          fill="url(#arrowNavy)"
        />
        <path
          d="M578 36 L660 12 L654 -2 L706 12 L670 50 L664 36 L584 60 Z"
          fill="url(#arrowCyan)"
        />
      </g>

      {/* Flowing musical staff & notes on the right */}
      <g fill="none" stroke="#083278" strokeOpacity="0.24" strokeWidth="1.4">
        <path d="M740 82 C 850 18, 995 102, 1140 34 C 1200 6, 1245 20, 1285 30" />
        <path d="M740 90 C 850 26, 995 110, 1140 42 C 1200 14, 1245 28, 1285 38" />
        <path d="M740 98 C 850 34, 995 118, 1140 50 C 1200 22, 1245 36, 1285 46" />
        <path d="M740 106 C 850 42, 995 126, 1140 58 C 1200 30, 1245 44, 1285 54" />
      </g>

      {/* Musical notes */}
      <g fill="#08286b" fillOpacity="0.34">
        <ellipse cx="834" cy="60" rx="8" ry="5.5" transform="rotate(-18 834 60)" />
        <rect x="840" y="25" width="3.5" height="35" />
        <ellipse cx="888" cy="48" rx="8" ry="5.5" transform="rotate(-18 888 48)" />
        <rect x="894" y="14" width="3.5" height="34" />
        <polygon points="840,25 897.5,14 897.5,22 840,33" />

        <ellipse cx="1018" cy="70" rx="7.5" ry="5" transform="rotate(-18 1018 70)" />
        <rect x="1024" y="34" width="3.2" height="36" />
        <path d="M1027 34 C 1039 38, 1043 48, 1036 56 C 1038 48, 1034 44, 1027 42 Z" />

        <ellipse cx="1152" cy="44" rx="8.5" ry="5.8" transform="rotate(-18 1152 44)" />
        <rect x="1158" y="8" width="3.6" height="36" />
        <ellipse cx="1208" cy="34" rx="8.5" ry="5.8" transform="rotate(-18 1208 34)" />
        <rect x="1214" y="0" width="3.6" height="34" />
        <polygon points="1158,8 1217.6,-1 1217.6,7 1158,16" />
      </g>

      {/* Swirl flourish on right */}
      <path
        d="M930 112 C 950 76, 995 76, 992 102 C 989 118, 965 114, 970 98 C 974 88, 984 91, 982 98"
        fill="none"
        stroke="#ffffff"
        strokeOpacity="0.45"
        strokeWidth="4"
        strokeLinecap="round"
      />
      <path
        d="M1068 115 C 1094 82, 1148 80, 1156 112"
        fill="none"
        stroke="#8df2ff"
        strokeOpacity="0.55"
        strokeWidth="4.5"
        strokeLinecap="round"
      />

      {/* Little 2000s Skype-style rainbow peeking from clouds */}
      <g opacity="0.88">
        <path
          d="M1066 112 A 42 42 0 0 1 1150 112"
          fill="none"
          stroke="url(#rainbowArc)"
          strokeWidth="12"
          strokeLinecap="round"
        />
        <path
          d="M1076 112 A 32 32 0 0 1 1140 112"
          fill="none"
          stroke="#ffffff"
          strokeOpacity="0.55"
          strokeWidth="4"
          strokeLinecap="round"
        />
      </g>

      {/* Glossy 3D-style Speaker emblem (inspired by image 1) */}
      <g transform="translate(752, 54) rotate(-14)">
        <ellipse cx="2" cy="14" rx="34" ry="26" fill="#052b63" fillOpacity="0.28" />
        <circle cx="0" cy="0" r="32" fill="url(#speakerRim)" stroke="#2c3e50" strokeWidth="1.5" />
        <circle cx="0" cy="0" r="24" fill="url(#speakerCone)" />
        <circle cx="0" cy="0" r="10" fill="#2c3846" stroke="#111820" strokeWidth="1.4" />
        <ellipse cx="-3" cy="-3" rx="4" ry="2.4" fill="#ffffff" fillOpacity="0.35" transform="rotate(-25 -3 -3)" />
        <circle cx="-18" cy="-18" r="2.6" fill="#708496" stroke="#ffffff" strokeWidth="0.8" />
        <circle cx="18" cy="-18" r="2.6" fill="#708496" stroke="#ffffff" strokeWidth="0.8" />
        <circle cx="-18" cy="18" r="2.6" fill="#708496" stroke="#ffffff" strokeWidth="0.8" />
        <circle cx="18" cy="18" r="2.6" fill="#708496" stroke="#ffffff" strokeWidth="0.8" />
      </g>

      {/* Glowing 2000s stars */}
      <g fill="url(#starGlow)">
        <polygon points="628,12 633,24 646,24 636,32 640,44 628,36 616,44 620,32 610,24 623,24" opacity="0.85" />
        <polygon points="818,16 821,23 829,23 823,28 825,35 818,30 811,35 813,28 807,23 815,23" opacity="0.72" />
        <polygon points="956,22 960,31 970,31 962,37 965,47 956,41 947,47 950,37 942,31 952,31" opacity="0.8" />
        <polygon points="1224,56 1227,63 1235,63 1229,68 1231,75 1224,70 1217,75 1219,68 1213,63 1221,63" opacity="0.75" />
      </g>

      {/* White fluffy cloud scallop along bottom edge (Skype 2000s signature) */}
      <path
        d="M0 124 L0 108 Q 22 92, 46 105 Q 74 84, 108 103 Q 138 82, 174 103 Q 204 86, 238 104 Q 272 82, 310 103 Q 344 85, 382 104 Q 416 82, 454 103 Q 490 85, 528 104 Q 564 81, 604 103 Q 638 86, 676 104 Q 714 82, 752 103 Q 788 85, 826 104 Q 862 82, 902 103 Q 936 86, 974 104 Q 1012 81, 1052 103 Q 1086 86, 1124 104 Q 1160 82, 1198 103 Q 1236 86, 1280 106 L1280 124 Z"
        fill="#f0f9ff"
      />
    </svg>
  )
}

export function SpeakerEmblem() {
  return (
    <svg
      className="speaker-emblem"
      viewBox="0 0 64 64"
      width="46"
      height="46"
      aria-hidden="true"
    >
      <defs>
        <linearGradient id="spkOuter" x1="0" y1="0" x2="1" y2="1">
          <stop offset="0%" stopColor="#ffffff" />
          <stop offset="50%" stopColor="#d3e3f1" />
          <stop offset="100%" stopColor="#7790a8" />
        </linearGradient>
        <radialGradient id="spkInner" cx="40%" cy="35%" r="62%">
          <stop offset="0%" stopColor="#4f6378" />
          <stop offset="55%" stopColor="#1b2633" />
          <stop offset="100%" stopColor="#0a0f17" />
        </radialGradient>
        <linearGradient id="spkBlueArrow" x1="0" y1="0" x2="1" y2="1">
          <stop offset="0%" stopColor="#3cd6ff" />
          <stop offset="100%" stopColor="#0072cf" />
        </linearGradient>
      </defs>
      {/* Decorative Frutiger Metro arrow & dots behind speaker */}
      <path
        d="M6 34 L22 14 L25 22 L40 16 L34 32 L26 29 L15 44 Z"
        fill="url(#spkBlueArrow)"
        opacity="0.72"
      />
      <circle cx="52" cy="14" r="5" fill="#7ec81e" opacity="0.7" />
      <circle cx="57" cy="24" r="2.8" fill="#00aff0" opacity="0.75" />
      {/* Speaker body */}
      <g transform="translate(34, 34)">
        <circle cx="0" cy="2" r="23" fill="#004d8c" fillOpacity="0.16" />
        <circle cx="0" cy="0" r="22" fill="url(#spkOuter)" stroke="#5b7691" strokeWidth="1.4" />
        <circle cx="0" cy="0" r="16" fill="url(#spkInner)" />
        <circle cx="0" cy="0" r="6.8" fill="#2d3c4d" stroke="#0c121a" strokeWidth="1.2" />
        <ellipse cx="-2" cy="-2" rx="2.8" ry="1.6" fill="#ffffff" fillOpacity="0.45" transform="rotate(-28 -2 -2)" />
        <circle cx="-12.5" cy="-12.5" r="1.9" fill="#6f879e" stroke="#ffffff" strokeWidth="0.7" />
        <circle cx="12.5" cy="-12.5" r="1.9" fill="#6f879e" stroke="#ffffff" strokeWidth="0.7" />
        <circle cx="-12.5" cy="12.5" r="1.9" fill="#6f879e" stroke="#ffffff" strokeWidth="0.7" />
        <circle cx="12.5" cy="12.5" r="1.9" fill="#6f879e" stroke="#ffffff" strokeWidth="0.7" />
      </g>
    </svg>
  )
}

export function PageBackdropArtwork() {
  return (
    <div className="page-backdrop" aria-hidden="true">
      <svg
        className="backdrop-corner backdrop-corner--left"
        viewBox="0 0 360 320"
        width="360"
        height="320"
      >
        <defs>
          <linearGradient id="bgArrowL" x1="0" y1="1" x2="1" y2="0">
            <stop offset="0%" stopColor="#0085d8" stopOpacity="0.16" />
            <stop offset="100%" stopColor="#4fe3ff" stopOpacity="0.06" />
          </linearGradient>
          <pattern id="bgStripesL" width="8" height="8" patternUnits="userSpaceOnUse" patternTransform="rotate(35)">
            <line x1="0" y1="0" x2="0" y2="8" stroke="#00a8ea" strokeWidth="2.5" strokeOpacity="0.14" />
          </pattern>
        </defs>
        <circle cx="70" cy="250" r="95" fill="url(#bgStripesL)" />
        <path
          d="M-20 270 L110 155 L92 135 L186 120 L150 205 L132 185 L12 298 Z"
          fill="url(#bgArrowL)"
        />
        <path
          d="M18 312 C 66 238, 152 246, 178 292 C 192 316, 154 322, 152 298"
          fill="none"
          stroke="#7ec81e"
          strokeOpacity="0.18"
          strokeWidth="6"
          strokeLinecap="round"
        />
      </svg>

      <svg
        className="backdrop-corner backdrop-corner--right"
        viewBox="0 0 380 320"
        width="380"
        height="320"
      >
        <defs>
          <linearGradient id="bgSwirlR" x1="0" y1="0" x2="1" y2="1">
            <stop offset="0%" stopColor="#00aff0" stopOpacity="0.16" />
            <stop offset="100%" stopColor="#1437a6" stopOpacity="0.12" />
          </linearGradient>
          <pattern id="bgDotsR" width="12" height="12" patternUnits="userSpaceOnUse">
            <circle cx="3" cy="3" r="1.9" fill="#007ac7" fillOpacity="0.12" />
          </pattern>
        </defs>
        <circle cx="290" cy="240" r="110" fill="url(#bgDotsR)" />
        <path
          d="M140 318 C 190 218, 295 215, 345 135"
          fill="none"
          stroke="url(#bgSwirlR)"
          strokeWidth="14"
          strokeLinecap="round"
        />
        <path
          d="M195 318 C 235 256, 305 262, 365 205"
          fill="none"
          stroke="#46d8ff"
          strokeOpacity="0.22"
          strokeWidth="7"
          strokeLinecap="round"
        />
        <polygon
          points="298,95 304,111 321,111 307,121 312,137 298,127 284,137 289,121 275,111 292,111"
          fill="#00aff0"
          fillOpacity="0.15"
        />
      </svg>
    </div>
  )
}
