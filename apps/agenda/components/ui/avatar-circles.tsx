import { cn } from "@/lib/utils"

// Magic UI's avatar stack (`shadcn add https://magicui.design/r/avatar-circles`),
// changed in two ways for an agenda: a person without a picture shows
// their initials, and a circle is a button only when the page gives it
// somewhere to go.
interface Avatar {
  imageUrl: string
  profileUrl?: string
  alt?: string
  initials?: string
  color?: string
}
interface AvatarCirclesProps {
  /** The class name to be applied to the component. */
  className?: string
  /** The class name of each circle: its size and its border. */
  circleClassName?: string
  /** Extra count shown in the trailing `+N` circle when greater than `0`. */
  numPeople?: number
  /** List of avatars with image URL, and optional initials, color and alt. */
  avatarUrls: Avatar[]
}

export const AvatarCircles = ({
  numPeople,
  className,
  circleClassName,
  avatarUrls,
}: AvatarCirclesProps) => {
  const circle = cn("h-10 w-10 rounded-full border-2 border-black", circleClassName)
  return (
    <div className={cn("z-10 flex -space-x-4 rtl:space-x-reverse", className)}>
      {avatarUrls.map((url, index) =>
        url.imageUrl ? (
          <img
            key={`${url.imageUrl.slice(-24)}-${index}`}
            className={cn(circle, "object-cover")}
            src={url.imageUrl}
            alt={url.alt ?? `Avatar ${index + 1}`}
          />
        ) : (
          <span
            key={`${url.initials}-${index}`}
            className={cn(circle, "flex items-center justify-center text-[10px] font-semibold text-white")}
            style={{ background: url.color ?? "#3f3f46" }}
            title={url.alt}
          >
            {url.initials}
          </span>
        ),
      )}
      {(numPeople ?? 0) > 0 && (
        <span className={cn(circle, "flex items-center justify-center bg-[#262626] text-center text-[10px] font-medium text-white")}>
          +{numPeople}
        </span>
      )}
    </div>
  )
}
