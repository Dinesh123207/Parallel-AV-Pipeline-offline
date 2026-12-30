export function parseTimestampDate(timestamp: string): string {
  const dateObj = new Date(timestamp);
  if (Number.isNaN(dateObj.getTime())) {
    return "N/A";
  }

  const year = dateObj.getFullYear();
  const month = String(dateObj.getMonth() + 1).padStart(2, "0");
  const day = String(dateObj.getDate()).padStart(2, "0");

  return `${day}-${month}-${year}`;
}

export function parseTimestampTime(timestamp: string): string {
  const dateObj = new Date(timestamp);
  if (Number.isNaN(dateObj.getTime())) {
    return "N/A";
  }

  const hours = String(dateObj.getHours()).padStart(2, "0");
  const minutes = String(dateObj.getMinutes()).padStart(2, "0");
  const seconds = String(dateObj.getSeconds()).padStart(2, "0");

  return `${hours}:${minutes}:${seconds}`;
}

export function handleQuarantine<T extends HTMLElement>(
  e: React.MouseEvent<T>,
  file: string
) {
  e.stopPropagation();
  console.log("Quarantine requested for file:", file);
}

export function handleRemove<T extends HTMLElement>(
  e: React.MouseEvent<T>,
  file: string
) {
  e.stopPropagation();
  console.log("Remove requested for file:", file);
}

type PathMapping = Record<string, string>;

export function mapThreatFiles(
  threatFiles: string[],
  pathMapping: PathMapping
): string[] {
  return threatFiles
    .map((filePath: string) => {
      const normalizedPath = filePath.toString().replace(/\\\\/g, "\\").toLowerCase();
      const match = normalizedPath.match(/\\vboxsvr\\share\\([^\\]+)\\(.+)/);
      if (!match) {
        return null;
      }

      const [, uuid, fileName] = match;
      const basePath = pathMapping[uuid];
      if (!basePath) {
        return null;
      }

      return `${basePath}\\${fileName}`;
    })
    .filter((path): path is string => path !== null);
}
