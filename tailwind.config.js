/** @type {import('tailwindcss').Config} */
export default {
  content: ['./index.html', './src/**/*.{ts,tsx}'],
  theme: {
    extend: {
      colors: {
        coal: '#171717', glass: '#2A2A2A', edge: 'rgba(255,255,255,0.08)',
        ivory: '#ECECEC', onyx: '#ECECEC', sage: '#ECECEC', muted: '#9B9B9B',
      },
      fontFamily: { sans: ['Manrope Variable', 'sans-serif'], mono: ['JetBrains Mono Variable', 'monospace'] },
    },
  },
}
