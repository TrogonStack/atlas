// The CLI embeds this viewer and the two projected revisions in a single HTML file.
import { createRoot } from 'react-dom/client';
import { ErrorBoundary } from './components/ErrorBoundary';
import { ReviewBoard, type ReviewSnapshot } from './components/ReviewBoard';
import './index.css';

const root = document.getElementById('root');
const data = document.getElementById('atlas-review');
if (root && data?.textContent) {
  // Leave the static summary intact if this runtime cannot read the snapshot.
  const review: ReviewSnapshot = JSON.parse(data.textContent);
  if (review.version === 1) {
    data.remove();
    createRoot(root).render(
      <ErrorBoundary>
        <ReviewBoard review={review} />
      </ErrorBoundary>,
    );
  }
}
