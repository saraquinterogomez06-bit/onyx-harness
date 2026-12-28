export function Mark({ size = 28 }: { size?: number }) {
  return <svg width={size} height={size} viewBox="0 0 80 84" fill="none" aria-hidden className="mark">
    <path d="M40 1 74 21 65 63 40 83 15 63 6 21Z" fill="#090909"/>
    <path d="M40 1 6 21 28 27Z" fill="#696969"/>
    <path d="M40 1 28 27 52 27Z" fill="#242424"/>
    <path d="M40 1 52 27 74 21Z" fill="#484848"/>
    <path d="M6 21 28 27 15 63Z" fill="#303030"/>
    <path d="M74 21 52 27 65 63Z" fill="#191919"/>
    <path d="M28 27 15 63 40 83Z" fill="#111111"/>
    <path d="M52 27 65 63 40 83Z" fill="#282828"/>
    <path d="M28 27 52 27 40 83Z" fill="#030303"/>
    <path d="M28 27 52 27 40 55Z" fill="#101010"/>
    <path d="M40 1 28 27 40 83 52 27 40 1M6 21 28 27H52L74 21" stroke="#ececec" strokeOpacity=".33" strokeWidth="1.3"/>
    <path d="M40 1 74 21 65 63 40 83 15 63 6 21Z" stroke="#bdbdbd" strokeOpacity=".83"
      strokeLinejoin="round" strokeWidth={size < 24 ? 3.4 : 2}/>
  </svg>
}
