import { BlobAvatar, blobTone, type BlobTone } from "../../components/BlobAvatar";
import "./crew.css";

/** The character of Claaky in the lists: always the same. */
export function ClaakyBlob({ size }: { size: number }) {
  return <BlobAvatar seed="galet" tone="leaf" size={size} />;
}

const FRIENDS: { seed: string; tone: BlobTone }[] = [
  { seed: "ciel", tone: "sun" },
  { seed: "plume", tone: "blue" },
  { seed: "menthe", tone: "rose" },
  { seed: "sable", tone: "lilac" },
  { seed: "olive", tone: "coral" },
];

/** The little characters of the lists, together. The one of `seed`, in the middle, is the same as in its list. */
export function Crew({ seed, tone = blobTone(seed) }: { seed: string; tone?: BlobTone }) {
  const [far, left, right, end] = FRIENDS.filter((friend) => friend.tone !== tone);
  return (
    <div className="taff-crew" aria-hidden="true">
      <BlobAvatar {...far} size={40} />
      <BlobAvatar {...left} size={54} />
      <BlobAvatar seed={seed} tone={tone} size={84} />
      <BlobAvatar {...right} size={54} />
      <BlobAvatar {...end} size={40} />
    </div>
  );
}
