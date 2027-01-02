/**
 * The Forge mark: the hexagon from `design/branding/forge-mark.svg`, drawn in
 * `currentColor` so it takes the colour of the tile it sits in (the accent
 * gradient behind `.brand .logo`). The brand file and the favicons show the
 * same logo with the light theme's colours; change them together.
 */
export function ForgeMark({ className = "i" }: { className?: string }) {
  return (
    <svg className={className} viewBox="10 10 44 44" fill="none" aria-hidden focusable="false">
      <path
        d="M50 39.9959V23.9959C49.9993 23.2944 49.8141 22.6055 49.4631 21.9982C49.112 21.3909 48.6075 20.8866 48 20.5359L34 12.5359C33.3919 12.1848 32.7021 12 32 12C31.2979 12 30.6081 12.1848 30 12.5359L16 20.5359C15.3925 20.8866 14.888 21.3909 14.5369 21.9982C14.1859 22.6055 14.0007 23.2944 14 23.9959V39.9959C14.0007 40.6973 14.1859 41.3863 14.5369 41.9936C14.888 42.6009 15.3925 43.1052 16 43.4559L30 51.4559C30.6081 51.807 31.2979 51.9918 32 51.9918C32.7021 51.9918 33.3919 51.807 34 51.4559L48 43.4559C48.6075 43.1052 49.112 42.6009 49.4631 41.9936C49.8141 41.3863 49.9993 40.6973 50 39.9959Z"
        stroke="currentColor"
        strokeWidth="4"
        strokeLinejoin="round"
      />
    </svg>
  );
}
