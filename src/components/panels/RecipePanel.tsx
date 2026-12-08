import type { RecipeDto } from '../../types/ipc';

interface RecipePanelProps {
  recipes: RecipeDto[];
  onApply: (id: string) => void;
}

export function RecipePanel({ recipes, onApply }: RecipePanelProps) {
  return (
    <aside className="panel">
      <h3>配方库</h3>
      {recipes.length === 0 ? <p className="muted">还没有保存的配方</p> : null}
      <ul>
        {recipes.map((recipe) => (
          <li key={recipe.id}>
            <button type="button" onClick={() => onApply(recipe.id)}>
              {recipe.name} · v{recipe.version}
            </button>
          </li>
        ))}
      </ul>
    </aside>
  );
}
